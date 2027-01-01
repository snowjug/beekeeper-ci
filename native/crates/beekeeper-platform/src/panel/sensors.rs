// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! What the notch panel shows of this PC now (`monitors.rs`, `batteria.rs`), read only when asked: nothing here runs
//! on its own.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

use beekeeper_core::panel::{Disk, Sensors};
use sysinfo::{DiskRefreshKind, Disks, System};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::CloseHandle,
    NetworkManagement::{
        IpHelper::{
            FreeMibTable, GetIfTable2, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, MIB_IF_ROW2,
            MIB_IF_TABLE2,
        },
        Ndis::IfOperStatusUp,
    },
    System::{
        Memory::{
            FILE_MAP_READ, MEMORY_BASIC_INFORMATION, MapViewOfFile, OpenFileMappingW,
            UnmapViewOfFile, VirtualQuery,
        },
        Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
    },
};

#[cfg(windows)]
use super::nvml;

/// The load and the network are told from the difference of two readings: a first sample, or one after longer than
/// `STALE`, takes them `PRIME` apart.
const STALE: Duration = Duration::from_secs(30);
const PRIME: Duration = Duration::from_millis(250);
/// A drive's space changes slowly, and asking may wake a disk.
const DISKS_KEPT: Duration = Duration::from_secs(30);

/// The bytes that each network adapter has received and sent since it came up.
type Octets = HashMap<String, (u64, u64)>;

/// Keeps what the next reading is compared with. NVML is loaded at the first sample, on Windows with an NVIDIA card.
pub struct Sampler {
    system: System,
    #[cfg(not(windows))]
    networks: sysinfo::Networks,
    octets: Octets,
    sampled: Option<Instant>,
    disks: Option<(Instant, Vec<Disk>)>,
    #[cfg(windows)]
    gpu: nvml::Probe,
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Sampler {
    pub fn new() -> Self {
        Sampler {
            system: System::new(),
            #[cfg(not(windows))]
            networks: sysinfo::Networks::new(),
            octets: Octets::new(),
            sampled: None,
            disks: None,
            #[cfg(windows)]
            gpu: nvml::Probe::default(),
        }
    }

    /// The load, memory, network and battery now, and on Windows an NVIDIA card's readings and the processor's
    /// temperature. The first sample, or one after a long pause, takes a quarter of a second.
    pub fn sample(&mut self) -> Sensors {
        if self.sampled.is_none_or(|at| at.elapsed() > STALE) {
            self.system.refresh_cpu_usage();
            self.octets = self.read_octets();
            self.sampled = Some(Instant::now());
            std::thread::sleep(PRIME);
        }
        self.system.refresh_cpu_usage();
        self.system.refresh_memory();
        let octets = self.read_octets();
        let elapsed = self
            .sampled
            .replace(Instant::now())
            .map_or(Duration::ZERO, |at| at.elapsed());
        let (net_down, net_up) = rates(&self.octets, &octets, elapsed);
        self.octets = octets;
        let total = self.system.total_memory();
        Sensors {
            cpu_load: share(self.system.global_cpu_usage()),
            cpu_temp_c: cpu_temperature(),
            ram_used: total.saturating_sub(self.system.available_memory()),
            ram_total: total,
            #[cfg(windows)]
            gpu: self.gpu.read(),
            #[cfg(not(windows))]
            gpu: None,
            net_down,
            net_up,
            battery: battery(),
        }
    }

    /// The internal drives and what is free on each, read again after half a minute.
    pub fn disks(&mut self) -> Vec<Disk> {
        match &self.disks {
            Some((read, disks)) if read.elapsed() < DISKS_KEPT => disks.clone(),
            _ => {
                let disks = read_disks();
                self.disks = Some((Instant::now(), disks.clone()));
                disks
            }
        }
    }

    #[cfg(not(windows))]
    fn read_octets(&mut self) -> Octets {
        self.networks.refresh(true);
        self.networks
            .iter()
            .filter(|(name, _)| counted(name))
            .map(|(name, data)| {
                let octets = (data.total_received(), data.total_transmitted());
                (name.clone(), octets)
            })
            .collect()
    }

    /// The adapters themselves, as `monitors.rs` counts them: virtual ones (as Hyper-V's, WSL's or a VPN's) would
    /// count their traffic a second time.
    #[cfg(windows)]
    fn read_octets(&mut self) -> Octets {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        // SAFETY: a place for the table, which Windows allocates.
        if unsafe { GetIfTable2(&mut table) } != 0 || table.is_null() {
            return Octets::new();
        }
        // SAFETY: the table holds `NumEntries` rows from the start of `Table`.
        let rows = unsafe {
            std::slice::from_raw_parts(
                (&raw const (*table).Table).cast::<MIB_IF_ROW2>(),
                (*table).NumEntries as usize,
            )
        };
        let octets = rows
            .iter()
            .filter(|row| hardware(row))
            .map(|row| {
                // SAFETY: every bit pattern of the id is a number.
                let adapter = unsafe { row.InterfaceLuid.Value };
                (adapter.to_string(), (row.InOctets, row.OutOctets))
            })
            .collect();
        // SAFETY: the table that Windows gave, freed once, after its last use.
        unsafe { FreeMibTable(table.cast_const().cast()) };
        octets
    }
}

/// Not the loopback, nor a bridge or a container's pair, which would count an adapter's traffic a second time.
#[cfg(not(windows))]
fn counted(name: &str) -> bool {
    !matches!(name, "lo" | "lo0")
        && !["veth", "docker", "br-", "virbr"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
}

/// A hardware adapter that is up: bit 0 of the flags says hardware, bit 1 a filter on it; the loopback and tunnels are
/// left out.
#[cfg(windows)]
fn hardware(row: &MIB_IF_ROW2) -> bool {
    row.OperStatus == IfOperStatusUp
        && row.Type != IF_TYPE_SOFTWARE_LOOPBACK
        && row.Type != IF_TYPE_TUNNEL
        && row.InterfaceAndOperStatusFlags._bitfield & 0b11 == 0b01
}

/// Bytes a second down and up between two readings `elapsed` apart. An adapter that was not in the first counts from
/// the next one on, so that plugging one in is no burst.
fn rates(before: &Octets, now: &Octets, elapsed: Duration) -> (u64, u64) {
    let seconds = elapsed.as_secs_f64();
    if seconds < 0.1 {
        return (0, 0);
    }
    let (mut down, mut up) = (0u64, 0u64);
    for (adapter, &(received, sent)) in now {
        if let Some(&(received_before, sent_before)) = before.get(adapter) {
            down = down.saturating_add(received.saturating_sub(received_before));
            up = up.saturating_add(sent.saturating_sub(sent_before));
        }
    }
    let per_second = |bytes: u64| (bytes as f64 / seconds).round() as u64;
    (per_second(down), per_second(up))
}

/// A percentage as a share, 0..=1.
fn share(percent: f32) -> f32 {
    if percent.is_finite() {
        (percent / 100.0).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn read_disks() -> Vec<Disk> {
    let listed =
        Disks::new_with_refreshed_list_specifics(DiskRefreshKind::nothing().with_storage());
    // Linux shows one device at several places (bind mounts, subvolumes).
    let mut devices = HashSet::new();
    let mut disks: Vec<Disk> = listed
        .list()
        .iter()
        .filter(|disk| !disk.is_removable() && disk.total_space() > 0)
        .filter(|disk| cfg!(windows) || devices.insert(disk.name().to_os_string()))
        .filter_map(|disk| {
            Some(Disk {
                name: drive_name(disk.mount_point())?,
                free: disk.available_space(),
                total: disk.total_space(),
            })
        })
        .collect();
    disks.sort_by(|a, b| a.name.cmp(&b.name));
    disks
}

/// "C:" for `C:\` on Windows, where a volume that is mounted in a folder is left out; elsewhere the mount point.
fn drive_name(mount: &Path) -> Option<String> {
    let mount = mount.to_str()?;
    if !cfg!(windows) {
        return Some(mount.to_string());
    }
    let drive = mount.trim_end_matches('\\');
    (drive.len() == 2 && drive.ends_with(':')).then(|| drive.to_string())
}

/// Percent, and whether the charger is in (which `batteria.rs` calls charging).
#[cfg(windows)]
fn battery() -> Option<(u8, bool)> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: the call writes into the structure that it is given.
    if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
        return None;
    }
    let battery = crate::parse::windows_battery(
        status.BatteryFlag,
        status.ACLineStatus,
        status.BatteryLifePercent,
        status.BatteryLifeTime,
    )?;
    Some((battery.percent?, battery.on_ac))
}

#[cfg(not(windows))]
fn battery() -> Option<(u8, bool)> {
    None
}

/// The processor's temperature, which MSI Afterburner shares while it runs: Windows tells none without a driver.
#[cfg(windows)]
fn cpu_temperature() -> Option<f32> {
    let name: Vec<u16> = "MAHMSharedMemory\0".encode_utf16().collect();
    // SAFETY: a name that ends with a nul.
    let mapping = unsafe { OpenFileMappingW(FILE_MAP_READ, 0, name.as_ptr()) };
    if mapping.is_null() {
        return None;
    }
    let mut temperature = None;
    // SAFETY: the mapping is open; all of it is viewed, for reading.
    let view = unsafe { MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0) };
    if !view.Value.is_null() {
        // SAFETY: a view that stays mapped until right after.
        temperature = unsafe { read_shared(view.Value.cast_const().cast()) };
        // SAFETY: mapped above, unmapped once.
        unsafe { UnmapViewOfFile(view) };
    }
    // SAFETY: opened above, closed once.
    unsafe { CloseHandle(mapping) };
    temperature
}

#[cfg(not(windows))]
fn cpu_temperature() -> Option<f32> {
    None
}

/// Reads a view of Afterburner's memory. Afterburner writes it meanwhile, so it is copied before it is read, only as
/// far as its header says and never past the view's end.
///
/// # Safety
/// `view` is the start of a mapped view.
#[cfg(windows)]
unsafe fn read_shared(view: *const u8) -> Option<f32> {
    let mut region = MEMORY_BASIC_INFORMATION::default();
    let size = size_of::<MEMORY_BASIC_INFORMATION>();
    // SAFETY: the structure and its size.
    if unsafe { VirtualQuery(view.cast(), &mut region, size) } == 0 {
        return None;
    }
    let copy = |length: usize| {
        let mut bytes = vec![0u8; length.min(region.RegionSize)];
        // SAFETY: the view has `RegionSize` readable bytes from its start, and the copy is no longer.
        unsafe { std::ptr::copy_nonoverlapping(view, bytes.as_mut_ptr(), bytes.len()) };
        bytes
    };
    let length = Mahm::read(&copy(Mahm::HEADER))?.length();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    afterburner_temperature(&copy(length), now)
}

/// The header of Afterburner's `MAHM_SHARED_MEMORY`: "MAHM", the version, its own size, how many entries follow it and
/// the size of each, and when they were written (seconds since 1970).
#[cfg(any(windows, test))]
struct Mahm {
    header: usize,
    entries: usize,
    entry: usize,
    written: u32,
}

#[cfg(any(windows, test))]
impl Mahm {
    const HEADER: usize = 24;
    const SIGNATURE: u32 = 0x4D41_484D;
    /// An entry begins with five strings of `MAX_PATH`, the name and the unit first; its value follows.
    const UNIT_AT: usize = 260;
    const VALUE_AT: usize = 5 * 260;

    /// None unless the sizes are ones that Afterburner could write.
    fn read(data: &[u8]) -> Option<Mahm> {
        if u32_at(data, 0)? != Self::SIGNATURE {
            return None;
        }
        let header = usize::try_from(u32_at(data, 8)?).ok()?;
        let entries = usize::try_from(u32_at(data, 12)?).ok()?.min(512);
        let entry = usize::try_from(u32_at(data, 16)?).ok()?;
        let sane =
            (Self::HEADER..=4096).contains(&header) && (Self::VALUE_AT + 4..=8192).contains(&entry);
        sane.then_some(Mahm {
            header,
            entries,
            entry,
            written: u32_at(data, 20)?,
        })
    }

    fn length(&self) -> usize {
        self.header + self.entries * self.entry
    }
}

#[cfg(any(windows, test))]
fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..)?.first_chunk::<4>()?;
    Some(u32::from_le_bytes(*bytes))
}

/// "CPU temperature" among the readings, in °C; None if they were not written in the last half minute, as after
/// Afterburner closed.
#[cfg(any(windows, test))]
fn afterburner_temperature(data: &[u8], now: u64) -> Option<f32> {
    let memory = Mahm::read(data)?;
    if now.abs_diff(u64::from(memory.written)) > 30 {
        return None;
    }
    let reading = data
        .get(memory.header..data.len().min(memory.length()))?
        .chunks(memory.entry)
        .find(|reading| reading.starts_with(b"CPU temperature\0"))?;
    let value = f32::from_bits(u32_at(reading, Mahm::VALUE_AT)?);
    // The unit ends in F where Afterburner shows Fahrenheit.
    let unit = reading
        .get(Mahm::UNIT_AT..2 * Mahm::UNIT_AT)?
        .split(|&byte| byte == 0)
        .next()?;
    let celsius = if unit.ends_with(b"F") {
        (value - 32.0) / 1.8
    } else {
        value
    };
    (celsius > 0.0 && celsius < 130.0).then_some(celsius)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Afterburner's memory with a GPU and a processor temperature, written at second 1000.
    fn afterburner(value: f32, unit: &[u8]) -> Vec<u8> {
        let mut data = vec![0u8; 32 + 2 * 1324];
        for (at, word) in [
            (0, Mahm::SIGNATURE),
            (8, 32),
            (12, 2),
            (16, 1324),
            (20, 1000),
        ] {
            data[at..at + 4].copy_from_slice(&word.to_le_bytes());
        }
        data[32..47].copy_from_slice(b"GPU temperature");
        let cpu = 32 + 1324;
        data[cpu..cpu + 15].copy_from_slice(b"CPU temperature");
        data[cpu + 260..cpu + 260 + unit.len()].copy_from_slice(unit);
        data[cpu + 1300..cpu + 1304].copy_from_slice(&value.to_le_bytes());
        data
    }

    #[test]
    fn afterburners_processor_temperature_is_read_while_it_is_fresh_and_whole() {
        let data = afterburner(56.5, b"\xB0C");
        assert_eq!(afterburner_temperature(&data, 1005), Some(56.5));
        assert_eq!(afterburner_temperature(&data, 2000), None, "closed");
        assert_eq!(afterburner_temperature(&data[..500], 1005), None);
        assert_eq!(
            afterburner_temperature(&afterburner(131.0, b"\xB0F"), 1005),
            Some(55.0)
        );
        assert_eq!(
            afterburner_temperature(&afterburner(f32::NAN, b""), 1005),
            None
        );
        // Sizes that it could not write are refused rather than read.
        for (at, word) in [(0, 0xDEAD_u32), (8, u32::MAX), (16, 12), (16, u32::MAX)] {
            let mut broken = data.clone();
            broken[at..at + 4].copy_from_slice(&word.to_le_bytes());
            assert_eq!(afterburner_temperature(&broken, 1005), None, "{at} {word}");
        }
    }

    #[test]
    fn network_rates_count_only_the_adapters_that_were_there_before() {
        let octets = |list: &[(&str, u64, u64)]| {
            list.iter()
                .map(|&(name, down, up)| (name.to_string(), (down, up)))
                .collect::<Octets>()
        };
        let before = octets(&[("eth", 1_000, 100), ("wifi", 5_000, 5_000)]);
        let now = octets(&[("eth", 3_000, 300), ("usb", 900_000, 900_000)]);
        assert_eq!(rates(&before, &now, Duration::from_secs(2)), (1_000, 100));
        assert_eq!(rates(&before, &now, Duration::from_millis(10)), (0, 0));
    }

    #[test]
    fn this_pc_is_sampled() {
        let mut sampler = Sampler::new();
        let sensors = sampler.sample();
        assert!(sensors.ram_total > 0 && sensors.ram_used <= sensors.ram_total);
        assert!((0.0..=1.0).contains(&sensors.cpu_load));
        assert!(sampler.disks().iter().all(|disk| disk.free <= disk.total));
    }
}
