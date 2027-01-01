//! The Windows side of the doctor's newer checks: the adapters, the connection and the proxy (and, while the internet
//! checks are on, the probes), the services of its table, the System and Application logs and the graphics drivers.
//! All are read with the rights of the user and change nothing.

use std::io::Read as _;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs};
use std::ptr::{null, null_mut};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use beekeeper_core::doctor::events::{self, Event, Log, Source};
use beekeeper_core::doctor::graphics::{self as drivers, Adapter};
use beekeeper_core::doctor::network::{
    self as net, Listed, Lookup, Network, Page, Ping, Probes, Proxy,
};
use beekeeper_core::doctor::services::{SERVICES, Service, Services, Start, State};
use beekeeper_core::doctor::{Gap, Probed};
use windows::Win32::Networking::NetworkListManager::{INetworkListManager, NetworkListManager};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance};
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_BUFFER_OVERFLOW, ERROR_INSUFFICIENT_BUFFER, ERROR_NO_DATA,
    ERROR_NO_MORE_ITEMS, ERROR_SERVICE_DOES_NOT_EXIST, ERROR_SUCCESS, ERROR_TIMEOUT, GetLastError,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Graphics::Gdi::{
    DISPLAY_DEVICE_MIRRORING_DRIVER, DISPLAY_DEVICEW, EnumDisplayDevicesW,
};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_MULTICAST,
    GetAdaptersAddresses, GetBestInterface, ICMP_ECHO_REPLY, IP_ADAPTER_ADDRESSES_LH, IP_SUCCESS,
    IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho,
};
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows_sys::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6, SOCKET_ADDRESS,
};
use windows_sys::Win32::System::EventLog::{
    EvtClose, EvtNext, EvtQuery, EvtQueryChannelPath, EvtQueryReverseDirection, EvtRender,
    EvtRenderEventXml,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};
use windows_sys::Win32::System::Services::{
    CloseServiceHandle, OpenSCManagerW, OpenServiceW, QUERY_SERVICE_CONFIGW, QueryServiceConfig2W,
    QueryServiceConfigW, QueryServiceStatusEx, SC_HANDLE, SC_MANAGER_CONNECT,
    SC_STATUS_PROCESS_INFO, SERVICE_CONFIG_DELAYED_AUTO_START_INFO, SERVICE_CONFIG_TRIGGER_INFO,
    SERVICE_DELAYED_AUTO_START_INFO, SERVICE_QUERY_CONFIG, SERVICE_QUERY_STATUS,
    SERVICE_STATUS_PROCESS, SERVICE_TRIGGER_INFO,
};

use crate::windows_com::Com;

const LOOKUP_TIME: Duration = Duration::from_secs(5);
const PAGE_TIME: Duration = Duration::from_secs(5);
const PINGS: usize = 4;
const PING_MS: u32 = 1000;
/// The longest that all the queries of a log may take.
const SYSTEM_TIME: Duration = Duration::from_secs(8);
const APPLICATION_TIME: Duration = Duration::from_secs(4);
const INTERNET_SETTINGS: &str = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";
const DISPLAY_CLASS: &str =
    r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";

/// A page of Windows Settings.
pub fn open_page(page: &str) -> bool {
    page.starts_with("ms-settings:") && crate::windows::open_url(page)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// # Safety
/// `ptr` is null or a nul-ended string.
unsafe fn text(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut length = 0;
    // SAFETY: nothing past the nul is read.
    while length < 4096 && unsafe { *ptr.add(length) } != 0 {
        length += 1;
    }
    // SAFETY: the units before the nul.
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(ptr, length) })
}

fn gap_of(error: u32) -> Gap {
    if error == ERROR_ACCESS_DENIED {
        Gap::Denied
    } else {
        Gap::Failed
    }
}

fn millis(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// A value of the registry of the type that `flags` asks for; none when it is not there.
fn registry(hive: HKEY, key: &str, name: &str, flags: u32) -> Option<Vec<u8>> {
    let (key, name) = (wide(key), wide(name));
    let mut data = vec![0u8; 4096];
    let mut size = data.len() as u32;
    // SAFETY: both strings end with a nul, and `data` holds `size` bytes, which the call writes back.
    let read = unsafe {
        RegGetValueW(
            hive,
            key.as_ptr(),
            name.as_ptr(),
            flags,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (read == ERROR_SUCCESS).then(|| {
        data.truncate(size as usize);
        data
    })
}

fn registry_text(data: Vec<u8>) -> String {
    let units: Vec<u16> = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .collect();
    String::from_utf16_lossy(&units)
        .trim_end_matches('\0')
        .to_string()
}

// ---- the network ------------------------------------------------------------------------------------------------------

/// How the PC is connected; the probes only when `internet`, the user's switch of the internet checks, is on.
pub fn network(internet: bool, go_on: &dyn Fn() -> bool) -> Probed<Network> {
    let listed = listed_adapters().ok();
    let proxy = proxy();
    // The fetch here does not go through the proxy of Windows: the page is asked only when none is set.
    let direct = proxy == Proxy::None;
    let probes =
        (internet && go_on()).then(|| probes(listed.as_deref().unwrap_or_default(), direct, go_on));
    Some(Ok(Network {
        adapters: listed.as_deref().map(net::adapters),
        connectivity: connectivity(),
        proxy: Some(proxy),
        probes,
    }))
}

/// # Safety
/// `address` is a socket address of Windows.
unsafe fn ip(address: &SOCKET_ADDRESS) -> Option<IpAddr> {
    let sockaddr = address.lpSockaddr;
    if sockaddr.is_null() {
        return None;
    }
    // SAFETY: a socket address begins with its family, which says which structure it is.
    unsafe {
        match (*sockaddr).sa_family {
            AF_INET => {
                let v4 = &*sockaddr.cast::<SOCKADDR_IN>();
                Some(IpAddr::V4(Ipv4Addr::from(
                    v4.sin_addr.S_un.S_addr.to_ne_bytes(),
                )))
            }
            AF_INET6 => {
                let v6 = &*sockaddr.cast::<SOCKADDR_IN6>();
                Some(IpAddr::V6(Ipv6Addr::from(v6.sin6_addr.u.Byte)))
            }
            _ => None,
        }
    }
}

fn listed_adapters() -> Result<Vec<Listed>, u32> {
    const FLAGS: u32 = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
    let mut size = 32 * 1024u32;
    // In words, so that the structures in it are aligned.
    let mut buffer: Vec<u64> = Vec::new();
    let mut result = ERROR_BUFFER_OVERFLOW;
    for _ in 0..3 {
        buffer.resize((size as usize).div_ceil(8), 0);
        // SAFETY: the buffer holds `size` bytes, which the call writes back when it is too small.
        result = unsafe {
            GetAdaptersAddresses(
                u32::from(AF_UNSPEC),
                FLAGS,
                null(),
                buffer.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if result != ERROR_BUFFER_OVERFLOW {
            break;
        }
    }
    match result {
        ERROR_SUCCESS => {}
        ERROR_NO_DATA => return Ok(Vec::new()),
        error => return Err(error),
    }
    let mut found = Vec::new();
    let mut next: *const IP_ADAPTER_ADDRESSES_LH = buffer.as_ptr().cast();
    while !next.is_null() && found.len() < 64 {
        // SAFETY: the list that the call wrote into the buffer, which lives until the function ends.
        let adapter = unsafe { &*next };
        let mut addresses = Vec::new();
        let mut unicast = adapter.FirstUnicastAddress;
        while !unicast.is_null() && addresses.len() < 32 {
            // SAFETY: a link of the adapter's list, and its address.
            let one = unsafe { &*unicast };
            addresses.extend(unsafe { ip(&one.Address) });
            unicast = one.Next;
        }
        let mut gateways = Vec::new();
        let mut gateway = adapter.FirstGatewayAddress;
        while !gateway.is_null() && gateways.len() < 16 {
            // SAFETY: a link of the adapter's list, and its address.
            let one = unsafe { &*gateway };
            gateways.extend(unsafe { ip(&one.Address) });
            gateway = one.Next;
        }
        let mut dns = Vec::new();
        let mut server = adapter.FirstDnsServerAddress;
        while !server.is_null() && dns.len() < 16 {
            // SAFETY: a link of the adapter's list, and its address.
            let one = unsafe { &*server };
            dns.extend(unsafe { ip(&one.Address) });
            server = one.Next;
        }
        found.push(Listed {
            // SAFETY: the union's structure is the one that Windows fills.
            index: unsafe { adapter.Anonymous1.Anonymous.IfIndex },
            if_type: adapter.IfType,
            // SAFETY: a string of the list.
            description: unsafe { text(adapter.Description) },
            up: adapter.OperStatus == IfOperStatusUp,
            speed: adapter.TransmitLinkSpeed,
            addresses,
            gateways,
            dns,
        });
        next = adapter.Next;
    }
    Ok(found)
}

/// What Windows says that the connection reaches: what it keeps for its icon in the taskbar, asked without traffic.
fn connectivity() -> Option<net::Connectivity> {
    let _com = Com::new(COINIT_MULTITHREADED);
    // SAFETY: COM is up on this thread, and the manager is let go before it ends.
    let flags = unsafe {
        let manager: INetworkListManager =
            CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL).ok()?;
        manager.GetConnectivity().ok()?
    };
    Some(net::connectivity(flags.0))
}

fn proxy() -> Proxy {
    let read = |name: &str, flags: u32| registry(HKEY_CURRENT_USER, INTERNET_SETTINGS, name, flags);
    let enabled = read("ProxyEnable", RRF_RT_REG_DWORD)
        .and_then(|data| <[u8; 4]>::try_from(data.as_slice()).ok())
        .map_or(0, u32::from_le_bytes);
    let server = read("ProxyServer", RRF_RT_REG_SZ).map(registry_text);
    let script = read("AutoConfigURL", RRF_RT_REG_SZ).map(registry_text);
    net::proxy(
        enabled,
        server.as_deref().unwrap_or_default(),
        script.as_deref().unwrap_or_default(),
    )
}

/// The internet checks (`doctor-network.ps1 -Probe 1`): the name of the one address of Microsoft that Windows asks is
/// looked up, the router is pinged, and, when `direct`, a small page of that address is fetched. Nothing of the user goes
/// with them.
/// Stop ends them between any two.
fn probes(listed: &[Listed], direct: bool, go_on: &dyn Fn() -> bool) -> Probes {
    let (lookup, found) = lookup();
    let router = best_interface(found.unwrap_or(Ipv4Addr::UNSPECIFIED))
        .and_then(|interface| net::router(listed, interface))
        .and_then(|router| ping(router, go_on));
    let page = (direct && matches!(lookup, Lookup::Found(_)) && go_on()).then(|| page(go_on));
    Probes {
        router,
        lookup,
        page,
    }
}

fn lookup() -> (Lookup, Option<Ipv4Addr>) {
    let started = Instant::now();
    let (send, receive) = mpsc::channel();
    // The system's resolver cannot be stopped: it is only waited for so long.
    std::thread::spawn(move || {
        let found = (net::PROBE_HOST, 80)
            .to_socket_addrs()
            .map(|found| found.collect::<Vec<_>>());
        let _ = send.send(found);
    });
    match receive.recv_timeout(LOOKUP_TIME) {
        Ok(Ok(found)) if !found.is_empty() => {
            let v4 = found.iter().find_map(|address| match address.ip() {
                IpAddr::V4(v4) => Some(v4),
                IpAddr::V6(_) => None,
            });
            (Lookup::Found(millis(started)), v4)
        }
        Ok(_) => (Lookup::Failed, None),
        Err(_) => (Lookup::TimedOut, None),
    }
}

/// The interface that the routing table names for an address (a look in the table, nothing is sent).
fn best_interface(to: Ipv4Addr) -> Option<u32> {
    let mut index = 0;
    // SAFETY: the address is given by value, in the order of the network, and `index` is the call's to write.
    let found = unsafe { GetBestInterface(u32::from_ne_bytes(to.octets()), &mut index) };
    (found == ERROR_SUCCESS).then_some(index)
}

fn ping(router: Ipv4Addr, go_on: &dyn Fn() -> bool) -> Option<Ping> {
    // SAFETY: the call takes nothing.
    let handle = unsafe { IcmpCreateFile() };
    if handle == INVALID_HANDLE_VALUE {
        return None;
    }
    let data = [0u8; 32];
    let times: Vec<Option<u64>> = (0..PINGS)
        .map(|_| {
            if !go_on() {
                return None;
            }
            // In words, so that the reply at its start is aligned: it holds the reply, the data and an ICMP error.
            let mut buffer = [0u64; 32];
            // SAFETY: the buffers are given with their sizes, and the handle is open.
            let heard = unsafe {
                IcmpSendEcho(
                    handle,
                    u32::from_ne_bytes(router.octets()),
                    data.as_ptr().cast(),
                    data.len() as u16,
                    null(),
                    buffer.as_mut_ptr().cast(),
                    size_of_val(&buffer) as u32,
                    PING_MS,
                )
            };
            // SAFETY: a reply was written at the start of the buffer.
            let reply = (heard > 0).then(|| unsafe { &*buffer.as_ptr().cast::<ICMP_ECHO_REPLY>() });
            reply
                .filter(|reply| reply.Status == IP_SUCCESS)
                .map(|reply| u64::from(reply.RoundTripTime))
        })
        .collect();
    // SAFETY: opened above, and closed once.
    unsafe { IcmpCloseHandle(handle) };
    Some(net::ping(&times))
}

/// The small page of Microsoft: no redirect is followed, no cookie or credential is sent, and at most a few bytes are
/// read. Without a name-resolution or IPv6 route that works, IPv4 alone is tried once more.
fn page(go_on: &dyn Fn() -> bool) -> Page {
    let fetch = |family: ureq::config::IpFamily| {
        let started = Instant::now();
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .max_redirects(0)
            .http_status_as_error(false)
            .ip_family(family)
            .user_agent("Beekeeper PC doctor (connection check)")
            .timeout_global(Some(PAGE_TIME))
            .build()
            .into();
        let failed = |error: ureq::Error| match error {
            ureq::Error::Timeout(_) => Page::TimedOut,
            _ => Page::Failed,
        };
        let mut response = match agent.get(net::PROBE_URL).call() {
            Ok(response) => response,
            Err(error) => return failed(error),
        };
        let status = response.status().as_u16();
        let mut body = Vec::new();
        let read = response
            .body_mut()
            .as_reader()
            .take(net::PROBE_BYTES as u64)
            .read_to_end(&mut body);
        match read {
            Ok(_) => net::page(status, &body, millis(started)),
            Err(_) => Page::Failed,
        }
    };
    match fetch(ureq::config::IpFamily::Any) {
        page @ (Page::Came(_) | Page::Portal(_)) => page,
        page if go_on() => match fetch(ureq::config::IpFamily::Ipv4Only) {
            again @ (Page::Came(_) | Page::Portal(_)) => again,
            _ => page,
        },
        page => page,
    }
}

// ---- the services -----------------------------------------------------------------------------------------------------

struct Handle(SC_HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: opened by the Service Control Manager, and closed once.
        unsafe { CloseServiceHandle(self.0) };
    }
}

/// The services of the doctor's table that this PC has: their state and how they are set to start.
pub fn services() -> Probed<Services> {
    Some(read_services())
}

fn read_services() -> Result<Services, Gap> {
    // SAFETY: this PC's database, with the right to connect only.
    let manager = unsafe { OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT) };
    if manager.is_null() {
        // SAFETY: right after the call that failed.
        return Err(gap_of(unsafe { GetLastError() }));
    }
    let manager = Handle(manager);
    let mut found = Services::default();
    for known in SERVICES {
        match service(&manager, known.name) {
            Ok(Some(service)) => found.list.push(service),
            Ok(None) => {}
            Err(gap) => {
                found.gap.get_or_insert(gap);
            }
        }
    }
    Ok(found)
}

/// None when this PC has no such service.
fn service(manager: &Handle, name: &'static str) -> Result<Option<Service>, Gap> {
    let wide_name = wide(name);
    let access = SERVICE_QUERY_STATUS | SERVICE_QUERY_CONFIG;
    // SAFETY: the name ends with a nul; the rights to query only.
    let handle = unsafe { OpenServiceW(manager.0, wide_name.as_ptr(), access) };
    if handle.is_null() {
        // SAFETY: right after the call that failed.
        return match unsafe { GetLastError() } {
            ERROR_SERVICE_DOES_NOT_EXIST => Ok(None),
            error => Err(gap_of(error)),
        };
    }
    let handle = Handle(handle);
    let mut status = SERVICE_STATUS_PROCESS::default();
    let mut needed = 0;
    // SAFETY: the structure is given with its size.
    let read = unsafe {
        QueryServiceStatusEx(
            handle.0,
            SC_STATUS_PROCESS_INFO,
            (&raw mut status).cast(),
            size_of::<SERVICE_STATUS_PROCESS>() as u32,
            &mut needed,
        )
    };
    if read == 0 {
        // SAFETY: right after the call that failed.
        return Err(gap_of(unsafe { GetLastError() }));
    }
    // A configuration is at most 8 KB; in words, so that the structure at its start is aligned.
    let mut buffer = vec![0u64; 1024];
    // SAFETY: the buffer is given with its size in bytes.
    let read = unsafe {
        QueryServiceConfigW(
            handle.0,
            buffer.as_mut_ptr().cast(),
            (buffer.len() * 8) as u32,
            &mut needed,
        )
    };
    if read == 0 {
        // SAFETY: right after the call that failed.
        return Err(gap_of(unsafe { GetLastError() }));
    }
    // SAFETY: the call wrote the structure at the start, and its strings after it in the buffer.
    let config = unsafe { &*buffer.as_ptr().cast::<QUERY_SERVICE_CONFIGW>() };
    // SAFETY: strings of the configuration.
    let (needs, display_name) =
        unsafe { (names(config.lpDependencies), text(config.lpDisplayName)) };
    let mut delayed = SERVICE_DELAYED_AUTO_START_INFO::default();
    // SAFETY: the structure is given with its size.
    let read = unsafe {
        QueryServiceConfig2W(
            handle.0,
            SERVICE_CONFIG_DELAYED_AUTO_START_INFO,
            (&raw mut delayed).cast(),
            size_of::<SERVICE_DELAYED_AUTO_START_INFO>() as u32,
            &mut needed,
        )
    };
    let delayed = read != 0 && delayed.fDelayedAutostart != 0;
    let mut triggers = vec![0u64; 1024];
    // SAFETY: the buffer is given with its size in bytes.
    let read = unsafe {
        QueryServiceConfig2W(
            handle.0,
            SERVICE_CONFIG_TRIGGER_INFO,
            triggers.as_mut_ptr().cast(),
            (triggers.len() * 8) as u32,
            &mut needed,
        )
    };
    // SAFETY: the call wrote the structure at the start of the buffer.
    let triggered =
        read != 0 && unsafe { (*triggers.as_ptr().cast::<SERVICE_TRIGGER_INFO>()).cTriggers } > 0;
    Ok(Some(Service {
        name,
        state: State::from_windows(status.dwCurrentState),
        start: Start::from_windows(config.dwStartType, delayed),
        triggered,
        needs,
        display_name,
    }))
}

/// The names of a list of services that ends with an empty one, without the groups, which begin with "+".
///
/// # Safety
/// `ptr` is null or such a list.
unsafe fn names(ptr: *const u16) -> Vec<String> {
    let mut found = Vec::new();
    let mut at = ptr;
    while !at.is_null() && found.len() < 64 {
        // SAFETY: a string of the list, whose end is an empty one.
        let name = unsafe { text(at) };
        if name.is_empty() {
            break;
        }
        // SAFETY: past this string and its nul, still inside the list.
        at = unsafe { at.add(name.encode_utf16().count() + 1) };
        found.push(name);
    }
    found.retain(|name| !name.starts_with('+'));
    found
}

// ---- the logs ---------------------------------------------------------------------------------------------------------

struct Query(isize);

impl Drop for Query {
    fn drop(&mut self) {
        // SAFETY: a handle of the event log, closed once.
        unsafe { EvtClose(self.0) };
    }
}

enum Taken {
    All,
    Cut,
    Late,
}

pub fn system_log() -> Probed<Log> {
    Some(read_log("System", events::SYSTEM, SYSTEM_TIME))
}

pub fn app_log() -> Probed<Log> {
    Some(read_log(
        "Application",
        events::APPLICATION,
        APPLICATION_TIME,
    ))
}

fn read_log(channel: &str, sources: &'static [Source], time: Duration) -> Result<Log, Gap> {
    let until = Instant::now() + time;
    let mut log = Log::default();
    let mut refused = None;
    for source in sources {
        if Instant::now() >= until {
            log.unread.push(source);
            continue;
        }
        match read_source(channel, source, until, &mut log.events) {
            Ok(Taken::All) => {}
            Ok(Taken::Cut) => log.cut.push(source),
            Ok(Taken::Late) => log.unread.push(source),
            Err(gap) => {
                log.unread.push(source);
                refused = Some(gap);
            }
        }
    }
    match refused {
        Some(gap) if log.unread.len() == sources.len() => Err(gap),
        _ => Ok(log),
    }
}

/// The newest records of one source, at most `MAX_PER_ID`.
fn read_source(
    channel: &str,
    source: &'static Source,
    until: Instant,
    found: &mut Vec<Event>,
) -> Result<Taken, Gap> {
    let (channel, query) = (wide(channel), wide(&events::query(source)));
    let flags = EvtQueryChannelPath | EvtQueryReverseDirection;
    // SAFETY: both strings end with a nul; this PC's log, newest first.
    let results = unsafe { EvtQuery(0, channel.as_ptr(), query.as_ptr(), flags) };
    if results == 0 {
        // SAFETY: right after the call that failed.
        return Err(gap_of(unsafe { GetLastError() }));
    }
    let results = Query(results);
    let mut buffer = vec![0u16; 8 * 1024];
    let mut taken = 0;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        let wait = u32::try_from(left.as_millis())
            .unwrap_or(u32::MAX)
            .min(2000);
        let mut handles = [0isize; 32];
        let mut returned = 0;
        // SAFETY: the array takes as many handles as it is told.
        let got = unsafe {
            EvtNext(
                results.0,
                handles.len() as u32,
                handles.as_mut_ptr(),
                wait,
                0,
                &mut returned,
            )
        };
        if got == 0 {
            // SAFETY: right after the call that failed.
            return match unsafe { GetLastError() } {
                ERROR_NO_MORE_ITEMS => Ok(Taken::All),
                ERROR_TIMEOUT => Ok(Taken::Late),
                error => Err(gap_of(error)),
            };
        }
        for &handle in &handles[..returned as usize] {
            let record = Query(handle);
            if taken < events::MAX_PER_ID {
                taken += 1;
                found.extend(
                    render(&record, &mut buffer).and_then(|xml| events::event(source, &xml)),
                );
            }
        }
        if taken >= events::MAX_PER_ID {
            return Ok(Taken::Cut);
        }
        if Instant::now() >= until {
            return Ok(Taken::Late);
        }
    }
}

/// A record as XML.
fn render(record: &Query, buffer: &mut Vec<u16>) -> Option<String> {
    for _ in 0..2 {
        let size = (buffer.len() * 2) as u32;
        let (mut used, mut count) = (0, 0);
        // SAFETY: the buffer is given with its size in bytes.
        let done = unsafe {
            EvtRender(
                0,
                record.0,
                EvtRenderEventXml,
                size,
                buffer.as_mut_ptr().cast(),
                &mut used,
                &mut count,
            )
        };
        if done != 0 {
            let units = (used as usize / 2).min(buffer.len());
            let xml = String::from_utf16_lossy(&buffer[..units]);
            return Some(xml.trim_end_matches('\0').to_string());
        }
        // SAFETY: right after the call that failed.
        if unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER || used > 256 * 1024 {
            return None;
        }
        buffer.resize((used as usize).div_ceil(2), 0);
    }
    None
}

// ---- the graphics drivers ---------------------------------------------------------------------------------------------

/// The drivers of the graphics adapters that show a picture, from their keys in the registry.
pub fn graphics() -> Probed<Vec<Adapter>> {
    let mut shown: Vec<String> = Vec::new();
    for index in 0..16 {
        // SAFETY: zeros are a valid structure; its size is set as the call wants it.
        let mut device: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
        device.cb = size_of::<DISPLAY_DEVICEW>() as u32;
        // SAFETY: the structure is the call's to write.
        if unsafe { EnumDisplayDevicesW(null(), index, &mut device, 0) } == 0 {
            break;
        }
        if device.StateFlags & DISPLAY_DEVICE_MIRRORING_DRIVER != 0 {
            continue;
        }
        let end = device
            .DeviceString
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(device.DeviceString.len());
        let name = String::from_utf16_lossy(&device.DeviceString[..end]);
        if !shown.contains(&name) {
            shown.push(name);
        }
    }
    if shown.is_empty() {
        return Some(Err(Gap::Failed));
    }
    let mut found: Vec<Adapter> = Vec::new();
    for index in 0..64 {
        let key = format!(r"{DISPLAY_CLASS}\{index:04}");
        let read =
            |name: &str| registry(HKEY_LOCAL_MACHINE, &key, name, RRF_RT_REG_SZ).map(registry_text);
        let Some(name) = read("DriverDesc").filter(|name| shown.contains(name)) else {
            continue;
        };
        let adapter = Adapter {
            provider: read("ProviderName").unwrap_or_default(),
            date: read("DriverDate").and_then(|date| drivers::driver_date(&date)),
            name,
        };
        // An adapter that was taken out keeps its key: of one name, the newest driver counts.
        match found.iter_mut().find(|known| known.name == adapter.name) {
            Some(known) if adapter.date > known.date => *known = adapter,
            Some(_) => {}
            None => found.push(adapter),
        }
    }
    Some(Ok(found))
}
