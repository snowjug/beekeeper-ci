// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! What the notch panel shows of this PC now (`monitors.rs`, `batteria.rs`), read only when asked: nothing here runs
//! on its own.

use std::collections::HashMap;
#[cfg(not(windows))]
use std::collections::HashSet;
use std::time::{Duration, Instant};

#[cfg(any(windows, test))]
use beekeeper_core::panel::Gpu;
use beekeeper_core::panel::{Disk, Sensors};
use sysinfo::System;
#[cfg(not(windows))]
use sysinfo::{DiskRefreshKind, Disks};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME},
    NetworkManagement::{
        IpHelper::{
            FreeMibTable, GetIfTable2, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, MIB_IF_ROW2,
            MIB_IF_TABLE2,
        },
        Ndis::IfOperStatusUp,
    },
    Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives},
    System::{
        Memory::{
            FILE_MAP_READ, MEMORY_BASIC_INFORMATION, MapViewOfFile, OpenFileMappingW,
            UnmapViewOfFile, VirtualQuery,
        },
        Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
        Threading::GetSystemTimes,
        WindowsProgramming::DRIVE_FIXED,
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
    /// The processors' idle and total time at the last reading.
    #[cfg(windows)]
    times: Option<(u64, u64)>,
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
            #[cfg(windows)]
            times: None,
            #[cfg(not(windows))]
            networks: sysinfo::Networks::new(),
            octets: Octets::new(),
            sampled: None,
            disks: None,
            #[cfg(windows)]
            gpu: nvml::Probe::default(),
        }
    }

    /// The load, memory, network and battery now, and on Windows a graphics card's readings (an NVIDIA card's from
    /// NVML, else any card's that MSI Afterburner tells) and the processor's temperature. The first sample, or one after
    /// a long pause, takes a quarter of a second.
    pub fn sample(&mut self) -> Sensors {
        if self.sampled.is_none_or(|at| at.elapsed() > STALE) {
            self.cpu_load();
            self.octets = self.read_octets();
            self.sampled = Some(Instant::now());
            std::thread::sleep(PRIME);
        }
        let cpu_load = self.cpu_load();
        self.system.refresh_memory();
        let octets = self.read_octets();
        let elapsed = self
            .sampled
            .replace(Instant::now())
            .map_or(Duration::ZERO, |at| at.elapsed());
        let (net_down, net_up) = rates(&self.octets, &octets, elapsed);
        self.octets = octets;
        let total = self.system.total_memory();
        let battery = battery();
        #[cfg(windows)]
        let (cpu_temp_c, gpu, gpu_asleep) = {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_secs());
            let shared = afterburner();
            let shared = shared.as_deref();
            // Afterburner's card only where NVML reads none.
            let (gpu, asleep) = match self.gpu.read(battery.is_some()) {
                nvml::Reading::Card(gpu) => (Some(gpu), false),
                nvml::Reading::Asleep => (None, true),
                nvml::Reading::Nothing => {
                    (shared.and_then(|data| afterburner_gpu(data, now)), false)
                }
            };
            (
                shared.and_then(|data| afterburner_temperature(data, now)),
                gpu,
                asleep,
            )
        };
        #[cfg(not(windows))]
        let (cpu_temp_c, gpu, gpu_asleep) = (None, None, false);
        Sensors {
            cpu_load,
            cpu_temp_c,
            ram_used: total.saturating_sub(self.system.available_memory()),
            ram_total: total,
            gpu,
            gpu_asleep,
            net_down,
            net_up,
            battery,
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

    /// The processors' load since the last reading, from their times as `monitors.rs` computes it.
    #[cfg(windows)]
    fn cpu_load(&mut self) -> f32 {
        let Some((idle, total)) = system_times() else {
            return 0.0;
        };
        let load = match self.times {
            Some((idle_before, total_before)) if total > total_before => {
                let idle = idle.saturating_sub(idle_before) as f64;
                let busy = 1.0 - idle / (total - total_before) as f64;
                (busy * 100.0).round().clamp(0.0, 100.0) as f32 / 100.0
            }
            _ => 0.0,
        };
        self.times = Some((idle, total));
        load
    }

    #[cfg(not(windows))]
    fn cpu_load(&mut self) -> f32 {
        self.system.refresh_cpu_usage();
        share(self.system.global_cpu_usage())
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

/// Idle, and kernel and user together (the kernel's holds the idle), in units of 100 ns.
#[cfg(windows)]
fn system_times() -> Option<(u64, u64)> {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: places for the three times.
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
        return None;
    }
    let units =
        |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    Some((units(idle), units(kernel) + units(user)))
}

/// A percentage as a share, 0..=1.
#[cfg(not(windows))]
fn share(percent: f32) -> f32 {
    if percent.is_finite() {
        (percent / 100.0).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The internal drives, or those that behave so, as "C:": no sticks, discs or network folders (`monitors.rs`).
#[cfg(windows)]
fn read_disks() -> Vec<Disk> {
    // SAFETY: no arguments.
    let drives = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|letter| (drives >> letter) & 1 == 1)
        .filter_map(|letter| {
            let name = format!("{}:", char::from(b'A' + letter));
            let root: Vec<u16> = format!("{name}\\").encode_utf16().chain([0]).collect();
            // SAFETY: a root that ends with a nul.
            if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED {
                return None;
            }
            let (mut free, mut total) = (0, 0);
            // SAFETY: places for the two sizes; the free space of all users is not asked.
            let told = unsafe {
                GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, std::ptr::null_mut())
            };
            (told != 0 && total > 0).then_some(Disk { name, free, total })
        })
        .collect()
}

#[cfg(not(windows))]
fn read_disks() -> Vec<Disk> {
    let listed =
        Disks::new_with_refreshed_list_specifics(DiskRefreshKind::nothing().with_storage());
    // Linux shows one device at several places (bind mounts, subvolumes).
    let mut devices = HashSet::new();
    let mut disks: Vec<Disk> = listed
        .list()
        .iter()
        .filter(|disk| !disk.is_removable() && disk.total_space() > 0)
        .filter(|disk| devices.insert(disk.name().to_os_string()))
        .filter_map(|disk| {
            Some(Disk {
                name: disk.mount_point().to_str()?.to_string(),
                free: disk.available_space(),
                total: disk.total_space(),
            })
        })
        .collect();
    disks.sort_by(|a, b| a.name.cmp(&b.name));
    disks
}

/// Percent, and whether the charger is in, which `batteria.rs` calls charging.
#[cfg(windows)]
fn battery() -> Option<(u8, bool)> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: the call writes into the structure that it is given.
    if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
        return None;
    }
    // A flag of 128 is no battery, of 255 unknown.
    (status.BatteryFlag & 128 == 0 && status.BatteryFlag != 255 && status.BatteryLifePercent <= 100)
        .then_some((status.BatteryLifePercent, status.ACLineStatus == 1))
}

#[cfg(not(windows))]
fn battery() -> Option<(u8, bool)> {
    None
}

/// A copy of what MSI Afterburner shares while it runs: the processor's temperature, which Windows tells none of
/// without a driver, and the graphics cards' readings.
#[cfg(windows)]
fn afterburner() -> Option<Vec<u8>> {
    let name: Vec<u16> = "MAHMSharedMemory\0".encode_utf16().collect();
    // SAFETY: a name that ends with a nul.
    let mapping = unsafe { OpenFileMappingW(FILE_MAP_READ, 0, name.as_ptr()) };
    if mapping.is_null() {
        return None;
    }
    let mut shared = None;
    // SAFETY: the mapping is open; all of it is viewed, for reading.
    let view = unsafe { MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0) };
    if !view.Value.is_null() {
        // SAFETY: a view that stays mapped until right after.
        shared = unsafe { copy_shared(view.Value.cast_const().cast()) };
        // SAFETY: mapped above, unmapped once.
        unsafe { UnmapViewOfFile(view) };
    }
    // SAFETY: opened above, closed once.
    unsafe { CloseHandle(mapping) };
    shared
}

/// Copies a view of Afterburner's memory. Afterburner writes it meanwhile, so it is copied before it is read, only as
/// far as its header says and never past the view's end.
///
/// # Safety
/// `view` is the start of a mapped view.
#[cfg(windows)]
unsafe fn copy_shared(view: *const u8) -> Option<Vec<u8>> {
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
    let length = Mahm::read(&copy(Mahm::HEADER_2))?.length();
    Some(copy(length))
}

/// The header of Afterburner's `MAHM_SHARED_MEMORY`: "MAHM", the version, its own size, how many entries follow it and
/// the size of each, when they were written (seconds since 1970) and, from version 2.0, how many graphics cards follow
/// the entries and the size of each.
#[cfg(any(windows, test))]
struct Mahm {
    header: usize,
    entries: usize,
    entry: usize,
    written: u32,
    cards: usize,
    card: usize,
}

#[cfg(any(windows, test))]
impl Mahm {
    /// The header's size before version 2.0, and from it.
    const HEADER: usize = 24;
    const HEADER_2: usize = 32;
    const SIGNATURE: u32 = 0x4D41_484D;
    /// An entry begins with five strings of `MAX_PATH`, the name and the unit first; its value follows, then its limits
    /// and flags, and from version 2.0 the number of its graphics card.
    const UNIT_AT: usize = 260;
    const VALUE_AT: usize = 5 * 260;
    const CARD_AT: usize = Self::VALUE_AT + 16;
    /// A card's entry begins with five strings, the third its name; its memory in KB follows.
    const NAME_AT: usize = 2 * 260;
    const MEMORY_AT: usize = 5 * 260;

    /// None unless the sizes are ones that Afterburner could write.
    fn read(data: &[u8]) -> Option<Mahm> {
        if u32_at(data, 0)? != Self::SIGNATURE {
            return None;
        }
        let word = |at| usize::try_from(u32_at(data, at)?).ok();
        let (header, entries, entry) = (word(8)?, word(12)?, word(16)?);
        let sane = (Self::HEADER..=4096).contains(&header)
            && entries <= 4096
            && (Self::VALUE_AT + 4..=8192).contains(&entry);
        let (cards, card) = word(24)
            .zip(word(28))
            .filter(|&(cards, card)| {
                header >= Self::HEADER_2
                    && cards <= 64
                    && (Self::MEMORY_AT + 4..=8192).contains(&card)
            })
            .unwrap_or_default();
        sane.then_some(Mahm {
            header,
            entries,
            entry,
            written: u32_at(data, 20)?,
            cards,
            card,
        })
    }

    /// Where the entries end and the graphics cards' table begins.
    fn entries_end(&self) -> usize {
        self.header + self.entries * self.entry
    }

    #[cfg(windows)]
    fn length(&self) -> usize {
        self.entries_end() + self.cards * self.card
    }

    /// The graphics card numbered `index`.
    fn card_entry<'a>(&self, data: &'a [u8], index: u32) -> Option<&'a [u8]> {
        let index = usize::try_from(index)
            .ok()
            .filter(|&index| index < self.cards)?;
        let at = self.entries_end() + index * self.card;
        data.get(at..at + self.card)
    }
}

#[cfg(any(windows, test))]
fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..)?.first_chunk::<4>()?;
    Some(u32::from_le_bytes(*bytes))
}

/// The entries, while they were written in the last half minute: not as after Afterburner closed.
#[cfg(any(windows, test))]
fn fresh_entries(data: &[u8], now: u64) -> Option<(Mahm, std::slice::Chunks<'_, u8>)> {
    let memory = Mahm::read(data)?;
    if now.abs_diff(u64::from(memory.written)) > 30 {
        return None;
    }
    let end = data.len().min(memory.entries_end());
    let entries = data.get(memory.header..end)?.chunks(memory.entry);
    Some((memory, entries))
}

/// The string at `at` of an entry, up to its nul.
#[cfg(any(windows, test))]
fn text_at(entry: &[u8], at: usize) -> &[u8] {
    let rest = entry.get(at..).unwrap_or_default();
    rest.split(|&byte| byte == 0).next().unwrap_or_default()
}

/// What an entry measures; None where Afterburner has no value (`FLT_MAX`).
#[cfg(any(windows, test))]
fn value_of(entry: &[u8]) -> Option<f32> {
    u32_at(entry, Mahm::VALUE_AT)
        .map(f32::from_bits)
        .filter(|&value| value.is_finite() && value < f32::MAX)
}

/// A temperature entry in whole °C, as LiquidNotch shows and compares them; None for one that no chip has.
#[cfg(any(windows, test))]
fn celsius(entry: &[u8]) -> Option<f32> {
    let value = value_of(entry)?;
    // The unit ends in F where Afterburner shows Fahrenheit.
    let celsius = if text_at(entry, Mahm::UNIT_AT).ends_with(b"F") {
        (value - 32.0) / 1.8
    } else {
        value
    };
    (celsius > 0.0 && celsius < 130.0).then(|| celsius.round())
}

/// "CPU temperature" among the readings, in °C.
#[cfg(any(windows, test))]
fn afterburner_temperature(data: &[u8], now: u64) -> Option<f32> {
    let (_, mut entries) = fresh_entries(data, now)?;
    celsius(entries.find(|entry| text_at(entry, 0) == b"CPU temperature")?)
}

/// The first graphics card with a temperature among the readings. Afterburner names what it measures "GPU
/// temperature", "GPU usage" (%), "Memory usage" (MB) and "Power" (W), and with more cards "GPU1 temperature", "GPU1
/// usage", "GPU1 memory usage" and "GPU1 power". What it does not tell stays zero, as with NVML; without a temperature
/// there is no card.
#[cfg(any(windows, test))]
fn afterburner_gpu(data: &[u8], now: u64) -> Option<Gpu> {
    let (memory, entries) = fresh_entries(data, now)?;
    let (temperature, number, temp_c) = entries.clone().find_map(|entry| {
        let number = text_at(entry, 0)
            .strip_prefix(b"GPU")?
            .strip_suffix(b" temperature")?;
        if !number.iter().all(u8::is_ascii_digit) {
            return None;
        }
        Some((entry, number, celsius(entry)?))
    })?;
    // A single card's memory and power have no "GPU" in their names; with more, each name has its card's number.
    let numbered = |alone: &str, name: &str| {
        if number.is_empty() {
            alone.to_string()
        } else {
            format!("GPU{} {name}", String::from_utf8_lossy(number))
        }
    };
    let measured = |name: String, unit: &str| {
        entries
            .clone()
            .filter(|entry| {
                text_at(entry, 0).eq_ignore_ascii_case(name.as_bytes())
                    && text_at(entry, Mahm::UNIT_AT) == unit.as_bytes()
            })
            .find_map(value_of)
            .filter(|&value| value >= 0.0)
    };
    let load = measured(numbered("GPU usage", "usage"), "%")
        .map_or(0.0, |percent| (percent / 100.0).min(1.0));
    let watts = measured(numbered("Power", "power"), "W").unwrap_or(0.0);
    let used = measured(numbered("Memory usage", "memory usage"), "MB")
        .map(|megabytes| (f64::from(megabytes) * f64::from(1u32 << 20)) as u64);
    let card = u32_at(temperature, Mahm::CARD_AT).and_then(|index| memory.card_entry(data, index));
    let name = card
        .map(|card| short_name(&String::from_utf8_lossy(text_at(card, Mahm::NAME_AT))))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "GPU".to_string());
    let total = card
        .and_then(|card| u32_at(card, Mahm::MEMORY_AT))
        .map_or(0, |kilobytes| u64::from(kilobytes) << 10);
    Some(Gpu {
        name,
        temp_c,
        load,
        watts,
        vram_used: used.unwrap_or(0),
        // Only beside what is used; and an integrated card's own share, which the use goes past, is not its total.
        vram_total: used.filter(|&used| used <= total).map_or(0, |_| total),
    })
}

/// "RTX 5070" from "NVIDIA GeForce RTX 5070", "RX 7800 XT" from "AMD Radeon RX 7800 XT", "UHD Graphics 770" from
/// "Intel(R) UHD Graphics 770".
#[cfg(any(windows, test))]
pub(super) fn short_name(name: &str) -> String {
    let name = name.replace("(R)", "").replace("(TM)", "");
    let name = name.trim();
    [
        "NVIDIA GeForce ",
        "NVIDIA ",
        "GeForce ",
        "AMD Radeon ",
        "AMD ",
        "Intel ",
    ]
    .iter()
    .find_map(|prefix| name.strip_prefix(prefix))
    // An AMD processor's own is "AMD Radeon Graphics": "Graphics" alone names nothing.
    .filter(|&rest| rest != "Graphics")
    .unwrap_or(name)
    .trim()
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Afterburner's memory (version 2.0) written at second 1000: entries as (name, unit, value, card's number), then
    /// the graphics cards as (name, memory in KB).
    fn memory(entries: &[(&str, &[u8], f32, u32)], cards: &[(&str, u32)]) -> Vec<u8> {
        let (entry, card) = (1324, 1304);
        let table = 32 + entries.len() * entry;
        let mut data = vec![0u8; table + cards.len() * card];
        let header = [
            Mahm::SIGNATURE,
            0x0002_0000,
            32,
            entries.len() as u32,
            entry as u32,
            1000,
            cards.len() as u32,
            card as u32,
        ];
        let mut put = |at: usize, bytes: &[u8]| data[at..at + bytes.len()].copy_from_slice(bytes);
        for (i, word) in header.into_iter().enumerate() {
            put(4 * i, &word.to_le_bytes());
        }
        for (i, &(name, unit, value, number)) in entries.iter().enumerate() {
            let at = 32 + i * entry;
            put(at, name.as_bytes());
            put(at + 260, unit);
            put(at + 1300, &value.to_le_bytes());
            put(at + 1316, &number.to_le_bytes());
        }
        for (i, &(name, kilobytes)) in cards.iter().enumerate() {
            let at = table + i * card;
            put(at + 520, name.as_bytes());
            put(at + 1300, &kilobytes.to_le_bytes());
        }
        data
    }

    /// With a GPU and a processor temperature.
    fn processor(value: f32, unit: &[u8]) -> Vec<u8> {
        memory(
            &[
                ("GPU temperature", b"", 0.0, 0),
                ("CPU temperature", unit, value, 0),
            ],
            &[],
        )
    }

    #[test]
    fn afterburners_processor_temperature_is_read_while_it_is_fresh_and_whole() {
        let data = processor(56.4, b"\xB0C");
        assert_eq!(afterburner_temperature(&data, 1005), Some(56.0));
        assert_eq!(afterburner_temperature(&data, 2000), None, "closed");
        assert_eq!(afterburner_temperature(&data[..500], 1005), None);
        assert_eq!(
            afterburner_temperature(&processor(131.0, b"\xB0F"), 1005),
            Some(55.0)
        );
        assert_eq!(
            afterburner_temperature(&processor(f32::NAN, b""), 1005),
            None
        );
        // Sizes that it could not write are refused rather than read.
        for (at, word) in [
            (0, 0xDEAD_u32),
            (8, u32::MAX),
            (12, u32::MAX),
            (16, 12),
            (16, u32::MAX),
        ] {
            let mut broken = data.clone();
            broken[at..at + 4].copy_from_slice(&word.to_le_bytes());
            assert_eq!(afterburner_temperature(&broken, 1005), None, "{at} {word}");
        }
    }

    #[test]
    fn afterburners_first_graphics_card_is_read_by_its_names() {
        // One card, in °F, beside what is the processor's or one program's.
        let one = memory(
            &[
                ("CPU temperature", b"\xB0C", 50.0, u32::MAX),
                ("GPU temperature", b"\xB0F", 146.0, 0),
                ("GPU usage", b"%", 37.0, 0),
                ("Memory usage \\ process", b"MB", 900.0, 0),
                ("Memory usage", b"MB", 4096.0, 0),
                ("Power", b"%", 60.0, 0),
                ("Power", b"W", 180.5, 0),
            ],
            &[("AMD Radeon RX 7800 XT", 16 << 20)],
        );
        let read = Gpu {
            name: "RX 7800 XT".to_string(),
            temp_c: 63.0,
            load: 0.37,
            watts: 180.5,
            vram_used: 4 << 30,
            vram_total: 16 << 30,
        };
        assert_eq!(afterburner_gpu(&one, 1005), Some(read));
        assert_eq!(afterburner_gpu(&one, 2000), None, "closed");
        // Of two cards, the first with a temperature, and only what is its own.
        let two = memory(
            &[
                ("GPU1 usage", b"%", 5.0, 0),
                ("GPU2 temperature", b"\xB0C", 70.0, 1),
                ("GPU1 power", b"W", 9.0, 0),
                ("GPU2 usage", b"%", 99.0, 1),
                ("GPU1 memory usage", b"MB", 1.0, 0),
                ("GPU2 memory usage", b"MB", 2048.0, 1),
            ],
            &[("Intel(R) HD Graphics 4600", 0), ("NVIDIA CMP 90HX", 0)],
        );
        let read = Gpu {
            name: "CMP 90HX".to_string(),
            temp_c: 70.0,
            load: 0.99,
            vram_used: 2 << 30,
            ..Gpu::default()
        };
        assert_eq!(afterburner_gpu(&two, 1000), Some(read));
        // No card without a temperature; no name, no value and no total past what is used are made up.
        let usage = memory(&[("GPU usage", b"%", 12.0, 0)], &[]);
        assert_eq!(afterburner_gpu(&usage, 1000), None);
        let integrated = memory(
            &[
                ("GPU temperature", b"\xB0C", 40.0, 0),
                ("GPU usage", b"%", f32::MAX, 0),
                ("Memory usage", b"MB", 900.0, 0),
            ],
            &[("", 512 << 10)],
        );
        let read = Gpu {
            name: "GPU".to_string(),
            temp_c: 40.0,
            vram_used: 900 << 20,
            ..Gpu::default()
        };
        assert_eq!(afterburner_gpu(&integrated, 1000), Some(read));
        assert_eq!(short_name("Intel(R) UHD Graphics 770"), "UHD Graphics 770");
        assert_eq!(short_name("AMD Radeon(TM) Graphics"), "AMD Radeon Graphics");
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

    #[test]
    fn the_drives_are_read_again_after_half_a_minute() {
        let kept = vec![Disk {
            name: "Z9:".into(),
            free: 1,
            total: 2,
        }];
        let mut sampler = Sampler::new();
        let ago = |secs| {
            Instant::now()
                .checked_sub(Duration::from_secs(secs))
                .expect("up for a minute")
        };
        sampler.disks = Some((ago(29), kept.clone()));
        assert_eq!(sampler.disks(), kept);
        sampler.disks = Some((ago(31), kept.clone()));
        assert_ne!(sampler.disks(), kept);
        proven("T22", "the fixed drives' free space read again every 30 s");
    }

    #[cfg(windows)]
    #[test]
    fn only_hardware_adapters_that_are_up_are_counted() {
        use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusDown;

        // SAFETY: a plain C struct, of which all zeroes is a value.
        let mut up: MIB_IF_ROW2 = unsafe { std::mem::zeroed() };
        up.OperStatus = IfOperStatusUp;
        up.InterfaceAndOperStatusFlags._bitfield = 0b01;
        assert!(hardware(&up));
        let mut down = up;
        down.OperStatus = IfOperStatusDown;
        let mut loopback = up;
        loopback.Type = IF_TYPE_SOFTWARE_LOOPBACK;
        let mut tunnel = up;
        tunnel.Type = IF_TYPE_TUNNEL;
        let mut filter = up;
        filter.InterfaceAndOperStatusFlags._bitfield = 0b11;
        let mut software = up;
        software.InterfaceAndOperStatusFlags._bitfield = 0;
        for row in [down, loopback, tunnel, filter, software] {
            assert!(!hardware(&row));
        }
        proven(
            "T22",
            "network speeds of hardware adapters that are up only: no loopback, tunnel or filter",
        );
    }

    /// Said past the test harness after the asserts before it, so that the Windows CI's report lists the checklist rows.
    #[allow(clippy::explicit_write)]
    fn proven(rows: &str, what: &str) {
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), "\nnotch seen {rows}: {what}");
    }
}
