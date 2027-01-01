//! How the PC is connected (`main/hive/doctor/network.ts`, `doctor-network.ps1`): the adapters, what Windows says that
//! the connection reaches, the proxy, and, only while the internet checks are on, what the router and the one address of
//! Microsoft that Windows itself asks answer. Told in kinds and numbers: never a name of a network, an address or a
//! server.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::LazyLock;

use regex_lite::Regex;

use super::{Check, Gap, Reading, Rule, Severity, listed};

pub const PROBE_HOST: &str = "www.msftconnecttest.com";
pub const PROBE_URL: &str = "http://www.msftconnecttest.com/connecttest.txt";
const PROBE_PAGE: &[u8] = b"Microsoft Connect Test";
/// The most of the page that is read.
pub const PROBE_BYTES: usize = 256;
const MAX_ADAPTERS: usize = 8;

// A link this slow (megabits a second), and answers this slow or this often lost (`thresholds.ts`).
const WIFI_SLOW: u64 = 50;
const CABLE_SLOW: u64 = 10;
const ROUTER_MS: u64 = 100;
const ROUTER_LOSS_PERCENT: usize = 20;
const LOOKUP_MS: u64 = 1000;
const FETCH_MS: u64 = 3000;

/// What is no real adapter of this PC: a virtual switch, a tunnel, a VPN, Bluetooth.
static VIRTUAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)virtual|vethernet|tap-windows|\btap\b|tunnel|wintun|wireguard|vpn|bluetooth|loopback|npcap|pseudo|miniport|teredo|isatap|6to4|docker|wsl")
        .expect("the pattern of virtual adapters is one")
});

const PUBLIC_DNS: &[&str] = &[
    "8.8.8.8",
    "8.8.4.4",
    "1.1.1.1",
    "1.0.0.1",
    "9.9.9.9",
    "149.112.112.112",
    "208.67.222.222",
    "208.67.220.220",
    "94.140.14.14",
    "94.140.15.15",
    "2001:4860:4860::8888",
    "2001:4860:4860::8844",
    "2606:4700:4700::1111",
    "2606:4700:4700::1001",
    "2620:fe::fe",
    "2620:fe::9",
];

/// An adapter as Windows lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listed {
    pub index: u32,
    /// `IfType`: 6 is Ethernet, 71 Wi-Fi.
    pub if_type: u32,
    pub description: String,
    pub up: bool,
    /// Bits a second; 0 or all ones when it is not known.
    pub speed: u64,
    pub addresses: Vec<IpAddr>,
    pub gateways: Vec<IpAddr>,
    pub dns: Vec<IpAddr>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Wifi,
    Ethernet,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Address {
    Assigned,
    /// One that it made up because the network gave it none.
    SelfMade,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dns {
    Router,
    Public,
    Other,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adapter {
    pub kind: Kind,
    pub up: bool,
    pub megabits: Option<u64>,
    pub address: Address,
    pub gateway: bool,
    pub dns: Dns,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connectivity {
    Internet,
    Local,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Proxy {
    None,
    Manual,
    Script,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ping {
    pub sent: usize,
    pub lost: usize,
    /// The middle answer.
    pub ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lookup {
    Found(u64),
    Failed,
    TimedOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Came(u64),
    /// Another page, as the sign-in page of a public network.
    Portal(u64),
    Failed,
    TimedOut,
}

/// What the internet checks found; none were made while they are off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Probes {
    pub router: Option<Ping>,
    pub lookup: Lookup,
    /// Asked only when the name was found.
    pub page: Option<Page>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Network {
    /// None when they could not be read.
    pub adapters: Option<Vec<Adapter>>,
    pub connectivity: Option<Connectivity>,
    pub proxy: Option<Proxy>,
    pub probes: Option<Probes>,
}

fn kind(listed: &Listed) -> Option<Kind> {
    if VIRTUAL.is_match(&listed.description) {
        return None;
    }
    match listed.if_type {
        71 => Some(Kind::Wifi),
        6 | 26 | 62 | 69 | 117 => Some(Kind::Ethernet),
        237 | 243 | 244 => Some(Kind::Other),
        _ => None,
    }
}

fn site_local(address: &Ipv6Addr) -> bool {
    address.segments()[0] & 0xffc0 == 0xfec0
}

fn address_state(addresses: &[IpAddr]) -> Address {
    let mut self_made = false;
    for address in addresses {
        match address {
            IpAddr::V4(v4) if v4.octets()[0] == 0 || v4.is_loopback() => {}
            IpAddr::V4(v4) if v4.is_link_local() => self_made = true,
            IpAddr::V6(v6)
                if v6.is_loopback()
                    || v6.is_unspecified()
                    || v6.is_multicast()
                    || v6.is_unicast_link_local()
                    || site_local(v6) => {}
            _ => return Address::Assigned,
        }
    }
    if self_made {
        Address::SelfMade
    } else {
        Address::None
    }
}

fn dns_kind(dns: &[IpAddr], gateways: &[IpAddr]) -> Dns {
    // Windows puts site-local servers on an adapter that has none.
    let servers: Vec<&IpAddr> = dns
        .iter()
        .filter(|server| !matches!(server, IpAddr::V6(v6) if site_local(v6)))
        .collect();
    let public = |server: &IpAddr| {
        PUBLIC_DNS
            .iter()
            .any(|each| each.parse::<IpAddr>().ok() == Some(*server))
    };
    if servers.is_empty() {
        Dns::None
    } else if servers.iter().any(|&server| gateways.contains(server)) {
        Dns::Router
    } else if servers.iter().any(|&server| public(server)) {
        Dns::Public
    } else {
        Dns::Other
    }
}

/// The real adapters of this PC.
pub fn adapters(listed: &[Listed]) -> Vec<Adapter> {
    listed
        .iter()
        .filter_map(|each| {
            let kind = kind(each)?;
            let up = each.up;
            let speed = each.speed;
            Some(Adapter {
                kind,
                up,
                megabits: (up && speed > 0 && speed < u64::MAX)
                    .then(|| speed.saturating_add(500_000) / 1_000_000),
                address: if up {
                    address_state(&each.addresses)
                } else {
                    Address::None
                },
                gateway: up && each.gateways.iter().any(|way| !way.is_unspecified()),
                dns: if up {
                    dns_kind(&each.dns, &each.gateways)
                } else {
                    Dns::None
                },
            })
        })
        .take(MAX_ADAPTERS)
        .collect()
}

/// The router that is asked: the IPv4 gateway of the connection that Windows uses, `interface`.
pub fn router(listed: &[Listed], interface: u32) -> Option<Ipv4Addr> {
    listed
        .iter()
        .filter(|each| {
            each.index == interface
                && each.up
                && kind(each).is_some()
                && address_state(&each.addresses) == Address::Assigned
        })
        .flat_map(|each| &each.gateways)
        .find_map(|way| match way {
            IpAddr::V4(v4) if !v4.is_unspecified() => Some(*v4),
            _ => None,
        })
}

/// From the flags of `INetworkListManager.GetConnectivity`.
pub fn connectivity(flags: i32) -> Connectivity {
    if flags & 0x440 != 0 {
        Connectivity::Internet
    } else if flags & 0x330 != 0 {
        Connectivity::Local
    } else {
        Connectivity::None
    }
}

/// From the values of the user's Internet Settings.
pub fn proxy(enabled: u32, server: &str, script: &str) -> Proxy {
    if enabled != 0 && !server.trim().is_empty() {
        Proxy::Manual
    } else if !script.trim().is_empty() {
        Proxy::Script
    } else {
        Proxy::None
    }
}

pub fn ping(times: &[Option<u64>]) -> Ping {
    let mut heard: Vec<u64> = times.iter().flatten().copied().collect();
    heard.sort_unstable();
    Ping {
        sent: times.len(),
        lost: times.len() - heard.len(),
        ms: heard.get(heard.len().saturating_sub(1) / 2).copied(),
    }
}

/// What a page that was fetched without following a redirect is.
pub fn page(status: u16, body: &[u8], ms: u64) -> Page {
    match status {
        300..=399 | 511 => Page::Portal(ms),
        200 if body == PROBE_PAGE => Page::Came(ms),
        200 => Page::Portal(ms),
        _ => Page::Failed,
    }
}

fn speed_words(megabits: u64) -> String {
    if megabits >= 1000 {
        format!("{} Gbps", (megabits as f64 / 100.0).round() / 10.0)
    } else {
        format!("{megabits} Mbps")
    }
}

fn millis(ms: u64) -> String {
    if ms >= 1000 {
        format!("{} s", (ms as f64 / 100.0).round() / 10.0)
    } else {
        format!("{ms} ms")
    }
}

fn kind_words(kind: Kind) -> &'static str {
    match kind {
        Kind::Wifi => "Wi-Fi",
        Kind::Ethernet => "Ethernet",
        Kind::Other => "Another adapter",
    }
}

fn adapter_words(adapter: &Adapter) -> String {
    let name = kind_words(adapter.kind);
    if !adapter.up {
        return format!("{name} not connected");
    }
    let speed = adapter
        .megabits
        .map(|megabits| format!(", {}", speed_words(megabits)))
        .unwrap_or_default();
    match adapter.address {
        Address::Assigned => format!("{name} connected{speed}"),
        _ => format!("{name} connected{speed}, with no address from the network"),
    }
}

fn is_slow(adapter: &Adapter) -> bool {
    let Some(megabits) = adapter.megabits.filter(|_| adapter.up && adapter.gateway) else {
        return false;
    };
    match adapter.kind {
        Kind::Wifi => megabits < WIFI_SLOW,
        Kind::Ethernet => megabits <= CABLE_SLOW,
        Kind::Other => false,
    }
}

fn figures(check: &mut Check, network: &Network) {
    if let Some(adapters) = &network.adapters {
        let words = if adapters.is_empty() {
            "none found".to_string()
        } else {
            adapters
                .iter()
                .map(adapter_words)
                .collect::<Vec<_>>()
                .join("; ")
        };
        check.figure("Network adapters", words);
    }
    if let Some(verdict) = network.connectivity {
        let words = match verdict {
            Connectivity::Internet => "the internet is reached",
            Connectivity::Local => "the local network, not the internet",
            Connectivity::None => "no connection",
        };
        check.figure("Windows says of the connection", words.to_string());
    }
    match network.proxy {
        Some(Proxy::Manual) => check.figure("Proxy", "set by hand in Windows".to_string()),
        Some(Proxy::Script) => check.figure("Proxy", "set by a script in Windows".to_string()),
        Some(Proxy::None) | None => {}
    }
    let Some(probes) = network.probes else {
        return;
    };
    if let Some(router) = probes.router {
        let words = match router.ms {
            Some(ms) => format!(
                "{} of {}, in {}",
                router.sent - router.lost,
                router.sent,
                millis(ms)
            ),
            None => format!("none of {} pings", router.sent),
        };
        check.figure("Router answers", words);
    }
    let lookup = match probes.lookup {
        Lookup::Found(ms) => format!("found in {}", millis(ms)),
        Lookup::Failed => "not found".to_string(),
        Lookup::TimedOut => "took too long".to_string(),
    };
    check.figure("Microsoft test name", lookup);
    if let Some(page) = probes.page {
        let words = match page {
            Page::Came(ms) => format!("as expected, in {}", millis(ms)),
            Page::Portal(ms) => format!("another page, in {}", millis(ms)),
            Page::Failed => "could not be fetched".to_string(),
            Page::TimedOut => "took too long".to_string(),
        };
        check.figure("Microsoft test page", words);
    }
}

/// `analyzeNetwork`: a part that was not read is never taken for one that is fine, or for one that is bad.
fn findings(check: &mut Check, network: &Network) {
    let known = network.adapters.is_some();
    let adapters = network.adapters.as_deref().unwrap_or_default();
    let up: Vec<&Adapter> = adapters.iter().filter(|adapter| adapter.up).collect();
    let assigned: Vec<&Adapter> = up
        .iter()
        .copied()
        .filter(|adapter| adapter.address == Address::Assigned)
        .collect();
    let verdict = network.connectivity;
    let online = verdict == Some(Connectivity::Internet);
    let router = network.probes.and_then(|probes| probes.router);
    let lookup = network.probes.map(|probes| probes.lookup);
    let page = network.probes.and_then(|probes| probes.page);
    // A page that came as it should beats what Windows keeps of an outage: it only checks now and then.
    let reached = matches!(page, Some(Page::Came(_)));
    let name_found = matches!(lookup, Some(Lookup::Found(_)));

    if known && up.is_empty() && !online && verdict != Some(Connectivity::Local) && !reached {
        let wifi = adapters.iter().any(|adapter| adapter.kind == Kind::Wifi);
        let cable = adapters
            .iter()
            .any(|adapter| adapter.kind == Kind::Ethernet);
        let mut said = vec!["No network adapter is connected."];
        if wifi {
            said.push("Wi-Fi is off or not joined to a network: turn it on, check that airplane mode is off, and pick your network in the Wi-Fi menu of the taskbar.");
        }
        if cable {
            said.push("The network cable is not connected: check that it is plugged in at both ends and that the router or switch is on.");
        }
        if !wifi && !cable {
            said.push("Windows finds no Wi-Fi or Ethernet adapter in this PC.");
        }
        check.find(
            Rule::NetOffline,
            Severity::Problem,
            "This PC is not connected to a network",
            said.join(" "),
        );
    }

    if known && !up.is_empty() && assigned.is_empty() && !online && !reached {
        let kinds: Vec<&str> = [Kind::Wifi, Kind::Ethernet, Kind::Other]
            .into_iter()
            .filter(|&kind| up.iter().any(|adapter| adapter.kind == kind))
            .map(kind_words)
            .collect();
        let are = if kinds.len() == 1 { "is" } else { "are" };
        check.find(
            Rule::NetNoAddress,
            Severity::Problem,
            "The network did not give this PC an address",
            format!(
                "{} {are} connected, but the network has not given this PC an address, so nothing can be reached. Restarting the router, or turning Wi-Fi off and on again (or taking the network cable out and putting it back in), usually fixes it.",
                listed(&kinds)
            ),
        );
    }

    let local_only = verdict == Some(Connectivity::Local)
        && (!known || up.is_empty() || !assigned.is_empty())
        && !reached;
    let no_way_out = known
        && !assigned.is_empty()
        && !assigned.iter().any(|adapter| adapter.gateway)
        && !online
        && !reached;
    if local_only || no_way_out {
        let mut said = Vec::new();
        if local_only {
            said.push("Windows says that this PC reaches the local network but not the internet. The fault is most likely the router or the internet provider, or a sign-in page is waiting (on public Wi-Fi, open a web page to sign in). Restarting the router and waiting a minute is the first thing to try.");
        }
        if no_way_out {
            said.push("This connection has no router set as the way out (a gateway), so nothing beyond the local network can be reached. If its address was set by hand, check it; otherwise restart the router.");
        }
        check.find(
            Rule::NetNoInternet,
            Severity::Problem,
            "Connected to the network, but not to the internet",
            said.join(" "),
        );
    }

    if known
        && !online
        && !name_found
        && !assigned.is_empty()
        && assigned.iter().all(|adapter| adapter.dns == Dns::None)
    {
        check.find(
            Rule::NetNoDns,
            Severity::Problem,
            "No DNS server is set",
            "This connection has no DNS server, so names such as the address of a website cannot be looked up. The router normally gives it: restart the router, or set the DNS server of the connection to automatic in Settings > Network & internet.".to_string(),
        );
    }

    let offline = matches!(verdict, Some(Connectivity::Local | Connectivity::None));
    if let Some(proxy @ (Proxy::Manual | Proxy::Script)) = network.proxy
        && offline
        && (!known || !up.is_empty())
        && !reached
    {
        let how = if proxy == Proxy::Manual {
            "set by hand"
        } else {
            "set by a script"
        };
        check.find(
            Rule::NetProxy,
            Severity::Warning,
            "A proxy is set",
            format!(
                "A proxy is {how} in Windows, and Windows says that this PC does not reach the internet. When the server of a proxy does not work, pages do not load. If you do not use a proxy on purpose, switch it off in Settings > Network & internet > Proxy."
            ),
        );
    }

    if reached && offline {
        check.find(
            Rule::NetVerdictDiffers,
            Severity::Info,
            "The internet works, though Windows says that it does not",
            "Windows says that this PC does not reach the internet, but the test page of Microsoft came as it should. What Windows says is kept for a while and can be out of date or wrong. If a program still cannot connect, the fault is more likely in that program or its settings.".to_string(),
        );
    }

    let slow: Vec<String> = adapters
        .iter()
        .filter(|adapter| is_slow(adapter))
        .map(|adapter| {
            let speed = speed_words(adapter.megabits.unwrap_or_default());
            match adapter.kind {
                Kind::Wifi => format!(
                    "The Wi-Fi link runs at only {speed}, which is slow. A weak signal (far from the router, or walls in between) or an old router is the usual cause. Moving closer to the router, or using a network cable, usually helps."
                ),
                _ => format!(
                    "The network cable link runs at only {speed}, which is slow for a cable. A damaged cable or port is the usual cause: try another cable."
                ),
            }
        })
        .collect();
    if !slow.is_empty() {
        check.find(
            Rule::NetLinkSlow,
            Severity::Warning,
            "The network link is slow",
            slow.join(" "),
        );
    }

    probe_findings(check, router, lookup, page);
}

fn probe_findings(
    check: &mut Check,
    router: Option<Ping>,
    lookup: Option<Lookup>,
    page: Option<Page>,
) {
    let silent = router.is_some_and(|router| router.lost >= router.sent);
    let lookup_failed = matches!(lookup, Some(Lookup::Failed | Lookup::TimedOut));
    let page_failed = matches!(page, Some(Page::Failed | Page::TimedOut));

    if matches!(page, Some(Page::Portal(_))) {
        check.find(
            Rule::NetPortal,
            Severity::Problem,
            "A sign-in page is in the way",
            "The small test page of Microsoft came back as another page, which is what the sign-in page of a public Wi-Fi (a hotel, a cafe, an office) or a filter does. Open a web page in your browser: the sign-in page should appear.".to_string(),
        );
    }
    if let Some(router) = router
        && silent
        && (lookup_failed || page_failed)
    {
        check.find(
            Rule::NetRouterSilent,
            Severity::Problem,
            "The router does not answer",
            format!(
                "The router was asked {} times and did not answer once, and the internet could not be reached. The router may be off, hung or out of range. Restart it (unplug it for ten seconds), and if you are on Wi-Fi, move closer to it.",
                router.sent
            ),
        );
    }
    if lookup_failed && !silent {
        let how = if lookup == Some(Lookup::TimedOut) {
            "took too long"
        } else {
            "failed"
        };
        check.find(
            Rule::NetDnsFailing,
            Severity::Problem,
            "Names cannot be looked up",
            format!(
                "Looking up the name of a Microsoft test address {how}. Either the DNS server, which turns the name of a website into an address, is not answering, or the internet behind the router is down. Restart the router and wait a minute; if it stays so, set the DNS server of the connection to automatic (or to a public one) in Settings > Network & internet."
            ),
        );
    }
    if page_failed && !silent {
        let found = if router.is_none() {
            "The name is found"
        } else {
            "The router answers and the name is found"
        };
        let how = if page == Some(Page::TimedOut) {
            "took too long to come"
        } else {
            "could not be fetched"
        };
        check.find(
            Rule::NetWebFailed,
            Severity::Problem,
            "The internet cannot be reached",
            format!(
                "{found}, but a small test page of Microsoft {how}. The internet connection of your provider may be down, or something that sits in the way (a proxy, a firewall) lets no web request through. Wait a few minutes and try again, restart the router, and look at Settings > Network & internet > Proxy."
            ),
        );
    }

    let mut slow = Vec::new();
    if let Some(router) = router
        && !silent
    {
        let mut parts = Vec::new();
        if router.lost * 100 >= ROUTER_LOSS_PERCENT * router.sent && router.lost > 0 {
            parts.push(format!(
                "{} of {} pings were lost",
                router.lost, router.sent
            ));
        }
        if let Some(ms) = router.ms.filter(|&ms| ms >= ROUTER_MS) {
            parts.push(format!("the middle answer took {}", millis(ms)));
        }
        if !parts.is_empty() {
            slow.push(format!(
                "The connection to the router is poor: {}. A weak Wi-Fi signal is the usual cause. Move closer to the router, or use a network cable.",
                parts.join(" and ")
            ));
        }
    }
    if let Some(Lookup::Found(ms)) = lookup
        && ms >= LOOKUP_MS
    {
        slow.push(format!(
            "Looking up a name took {}, and every web page waits for that. The DNS server is slow: restart the router, or set the DNS server of the connection to a faster one.",
            millis(ms)
        ));
    }
    if let Some(Page::Came(ms)) = page
        && ms >= FETCH_MS
    {
        slow.push(format!(
            "A small page of Microsoft took {} to arrive. The line to your provider is slow or busy right now. Wait a while and try again; restart the router if it stays so.",
            millis(ms)
        ));
    }
    if !slow.is_empty() {
        check.find(
            Rule::NetSlow,
            Severity::Warning,
            "The connection is slow",
            slow.join(" "),
        );
    }
}

pub(super) fn rules(check: &mut Check, reading: &Reading) {
    let Some(read) = &reading.network else {
        return;
    };
    let network = match read {
        Ok(network) => network,
        Err(gap) => return check.missed("the network", *gap),
    };
    if network.adapters.is_none() {
        check.missed("the network adapters", Gap::Failed);
    }
    figures(check, network);
    findings(check, network);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doctor::tests::healthy;

    fn address(text: &str) -> IpAddr {
        text.parse().unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
    }

    fn wifi(up: bool) -> Listed {
        Listed {
            index: 7,
            if_type: 71,
            description: "Intel(R) Wi-Fi 6 AX201 160MHz".into(),
            up,
            speed: 866_000_000,
            addresses: vec![address("fe80::1"), address("192.168.1.20")],
            gateways: vec![address("192.168.1.1")],
            dns: vec![address("192.168.1.1")],
        }
    }

    fn checked(network: Network) -> Check {
        let mut reading = healthy();
        reading.network = Some(Ok(network));
        crate::doctor::check(&reading)
    }

    fn rules_of(check: &Check) -> Vec<Rule> {
        check.findings.iter().map(|finding| finding.rule).collect()
    }

    #[test]
    fn the_real_adapters_are_told_by_their_kind_address_and_name_server() {
        let mut virtual_switch = wifi(true);
        virtual_switch.description = "Hyper-V Virtual Ethernet Adapter".into();
        virtual_switch.if_type = 6;
        let mut cable = wifi(true);
        cable.description = "Realtek PCIe GbE Family Controller".into();
        cable.if_type = 6;
        cable.addresses = vec![address("169.254.3.4")];
        cable.gateways = Vec::new();
        cable.dns = vec![address("fec0:0:0:ffff::1")];
        let listed = [virtual_switch, wifi(true), cable];
        let found = adapters(&listed);
        assert_eq!(found.len(), 2);
        assert_eq!(adapter_words(&found[0]), "Wi-Fi connected, 866 Mbps");
        assert_eq!(found[0].dns, Dns::Router);
        assert_eq!(found[1].address, Address::SelfMade);
        assert_eq!(found[1].dns, Dns::None);
        assert_eq!(router(&listed, 7), Some(Ipv4Addr::new(192, 168, 1, 1)));
    }

    #[test]
    fn no_connection_and_a_sign_in_page_are_problems_and_a_working_one_is_not() {
        let found = checked(Network {
            adapters: Some(adapters(&[wifi(false)])),
            connectivity: Some(connectivity(0)),
            ..Network::default()
        });
        assert_eq!(rules_of(&found), [Rule::NetOffline]);
        assert_eq!(found.findings[0].fix, Some(crate::doctor::Fix::Network));

        let mut online = Network {
            adapters: Some(adapters(&[wifi(true)])),
            connectivity: Some(connectivity(0x40)),
            proxy: Some(proxy(0, "", "")),
            probes: Some(Probes {
                router: Some(ping(&[Some(3), Some(2), None, Some(4)])),
                lookup: Lookup::Found(20),
                page: Some(page(200, b"Microsoft Connect Test", 80)),
            }),
        };
        assert_eq!(rules_of(&checked(online.clone())), [Rule::NetSlow]);
        online.probes = Some(Probes {
            router: Some(ping(&[Some(3); 4])),
            lookup: Lookup::Found(20),
            page: Some(page(302, b"", 80)),
        });
        assert_eq!(rules_of(&checked(online.clone())), [Rule::NetPortal]);
        online.probes = None;
        assert!(checked(online).findings.is_empty());
    }
}
