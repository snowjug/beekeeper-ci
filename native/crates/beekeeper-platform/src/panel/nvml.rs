// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! An NVIDIA card's readings through NVML (`monitors.rs`), loaded while the app runs: a PC without one has no
//! `nvml.dll`, and nothing links to it. A laptop with a second graphics chip powers the NVIDIA card down while nothing
//! uses it; a card that sleeps is not woken to be read.

use std::ffi::{CStr, c_void};
use std::time::{Duration, Instant};

use beekeeper_core::panel::{Gpu, log};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_PropertyW, CR_SUCCESS, DIGCF_PRESENT, GUID_DEVCLASS_DISPLAY, SP_DEVINFO_DATA,
    SPDRP_HARDWAREID, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDeviceRegistryPropertyW,
};
use windows_sys::Win32::Devices::Properties::{DEVPKEY_Device_PowerData, DEVPROPTYPE};
use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows_sys::Win32::System::Power::PowerDeviceD3;

use super::sensors::short_name;

const SUCCESS: u32 = 0;
/// `NVML_TEMPERATURE_GPU`.
const TEMPERATURE_GPU: u32 = 0;
/// After a card stopped answering (as while its driver is updated), how long until NVML is loaded again.
const RETRY: Duration = Duration::from_secs(60);
/// How long an idle card of such a laptop is left alone, so that it can power itself down.
const REST: Duration = Duration::from_secs(30);

type Device = *mut c_void;
/// `nvmlInit_v2` and `nvmlShutdown`.
type Control = unsafe extern "C" fn() -> u32;
type HandleByIndex = unsafe extern "C" fn(u32, *mut Device) -> u32;
type DeviceName = unsafe extern "C" fn(Device, *mut u8, u32) -> u32;
type Temperature = unsafe extern "C" fn(Device, u32, *mut u32) -> u32;
type UtilizationRates = unsafe extern "C" fn(Device, *mut Utilization) -> u32;
type MemoryInfo = unsafe extern "C" fn(Device, *mut Memory) -> u32;
type PowerUsage = unsafe extern "C" fn(Device, *mut u32) -> u32;

/// `nvmlUtilization_t`, percentages.
#[repr(C)]
#[derive(Default)]
struct Utilization {
    gpu: u32,
    memory: u32,
}

/// `nvmlMemory_t`, bytes.
#[repr(C)]
#[derive(Default)]
struct Memory {
    total: u64,
    free: u64,
    used: u64,
}

/// What the NVIDIA card tells now.
pub(super) enum Reading {
    Card(Gpu),
    /// A laptop's card that is powered down.
    Asleep,
    /// No NVIDIA card, or none that answers.
    Nothing,
}

/// Where NVML stands on this PC. Nothing is loaded before the first reading. Where it reads no card, the sampler asks
/// MSI Afterburner.
#[derive(Default)]
pub(super) struct Probe {
    nvml: Nvml,
    /// The device nodes of the NVIDIA cards that sit beside an Intel or AMD chip; None before the first reading.
    sleepers: Option<Vec<u32>>,
    /// The last reading of an idle card, shown while it is left to power down.
    resting: Option<(Instant, Gpu)>,
}

#[derive(Default)]
enum Nvml {
    #[default]
    Untried,
    Ready(Card),
    /// No NVML or no NVIDIA card: it is not looked for again.
    Absent,
    Lost(Instant),
}

impl Probe {
    /// The first card's readings; `laptop` where there is a battery to save.
    pub(super) fn read(&mut self, laptop: bool) -> Reading {
        let sleepers: &[u32] = self.sleepers.get_or_insert_with(|| hybrid(&adapters()));
        let sleeps = laptop && !sleepers.is_empty();
        if sleeps {
            if sleepers.iter().all(|&node| powered_down(node)) {
                self.resting = None;
                log::why(
                    "gpu",
                    "the NVIDIA card is powered down: it is not woken to be read",
                );
                return Reading::Asleep;
            }
            if let Some((at, gpu)) = &self.resting
                && at.elapsed() < REST
            {
                return Reading::Card(gpu.clone());
            }
        }
        let Some(gpu) = self.nvml.read() else {
            return Reading::Nothing;
        };
        self.resting = (sleeps && gpu.load == 0.0).then(|| (Instant::now(), gpu.clone()));
        Reading::Card(gpu)
    }
}

impl Nvml {
    fn read(&mut self) -> Option<Gpu> {
        match self {
            Nvml::Untried => {
                *self = Card::load().map_or(Nvml::Absent, Nvml::Ready);
                if matches!(self, Nvml::Absent) {
                    log::why("gpu", "no NVIDIA readings: nvml.dll or a card is missing");
                }
            }
            Nvml::Lost(at) if at.elapsed() >= RETRY => {
                *self = Card::load().map_or_else(|| Nvml::Lost(Instant::now()), Nvml::Ready);
            }
            _ => {}
        }
        let Nvml::Ready(card) = self else {
            return None;
        };
        let read = card.read();
        if read.is_none() {
            log::why("gpu", "the NVIDIA card stopped answering");
            *self = Nvml::Lost(Instant::now());
        }
        read
    }
}

/// The present display adapters: their device nodes and hardware ids.
fn adapters() -> Vec<(u32, String)> {
    let mut found = Vec::new();
    // SAFETY: the present devices of the display class, of every enumerator.
    let list = unsafe {
        SetupDiGetClassDevsW(
            &GUID_DEVCLASS_DISPLAY,
            std::ptr::null(),
            std::ptr::null_mut(),
            DIGCF_PRESENT,
        )
    };
    if list == INVALID_HANDLE_VALUE as isize {
        return found;
    }
    // SAFETY: a plain struct, whose size is set before the call that takes it.
    let mut info: SP_DEVINFO_DATA = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
    let mut index = 0;
    // SAFETY: the list and a place for each of its devices.
    while unsafe { SetupDiEnumDeviceInfo(list, index, &mut info) } != 0 {
        index += 1;
        let mut id = [0u16; 512];
        // SAFETY: the buffer, and its length in bytes.
        let told = unsafe {
            SetupDiGetDeviceRegistryPropertyW(
                list,
                &info,
                SPDRP_HARDWAREID,
                std::ptr::null_mut(),
                id.as_mut_ptr().cast(),
                size_of_val(&id) as u32,
                std::ptr::null_mut(),
            )
        };
        if told != 0 {
            // The first of the ids, each ending with a nul.
            let first = id.split(|&unit| unit == 0).next().unwrap_or_default();
            found.push((info.DevInst, String::from_utf16_lossy(first)));
        }
    }
    // SAFETY: the list from above, freed once.
    unsafe { SetupDiDestroyDeviceInfoList(list) };
    found
}

/// The maker of a PCI device's hardware id ("PCI\VEN_10DE&...").
fn maker(id: &str) -> Option<u16> {
    let at = id.find("VEN_")? + 4;
    u16::from_str_radix(id.get(at..at + 4)?, 16).ok()
}

/// The NVIDIA cards among `adapters`, only beside an Intel or AMD chip that can drive the screen without them.
fn hybrid(adapters: &[(u32, String)]) -> Vec<u32> {
    let second = adapters
        .iter()
        .any(|(_, id)| matches!(maker(id), Some(0x8086 | 0x1002)));
    if !second {
        return Vec::new();
    }
    adapters
        .iter()
        .filter(|(_, id)| maker(id) == Some(0x10de))
        .map(|&(node, _)| node)
        .collect()
}

/// Whether Windows last put the device in D3, its power off. Asking Windows does not wake the device.
fn powered_down(node: u32) -> bool {
    // `CM_POWER_DATA`: its size, then the device's most recent power state.
    let mut data = [0u32; 16];
    let mut size = size_of_val(&data) as u32;
    let mut kind: DEVPROPTYPE = 0;
    // SAFETY: a property of a device node, into a buffer of the size given.
    let told = unsafe {
        CM_Get_DevNode_PropertyW(
            node,
            &DEVPKEY_Device_PowerData,
            &mut kind,
            data.as_mut_ptr().cast(),
            &mut size,
            0,
        )
    };
    told == CR_SUCCESS && size >= 8 && data[1] == PowerDeviceD3 as u32
}

/// A loaded DLL, freed when dropped.
struct Library(HMODULE);

impl Library {
    /// `nvml.dll` from System32 alone, where Windows 11's drivers put it: never from the app's folder, the working
    /// folder or a path that the environment names, so that no other `nvml.dll` is run.
    fn open() -> Option<Library> {
        let name: Vec<u16> = "nvml.dll\0".encode_utf16().collect();
        // SAFETY: a name that ends with a nul.
        let module = unsafe {
            LoadLibraryExW(
                name.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if module.is_null() {
            return None;
        }
        Some(Library(module))
    }

    /// # Safety
    /// `T` is the type of the function pointer that `name` is.
    unsafe fn function<T: Copy>(&self, name: &CStr) -> Option<T> {
        const { assert!(size_of::<T>() == size_of::<usize>()) };
        // SAFETY: a loaded module and a name that ends with a nul.
        let address = unsafe { GetProcAddress(self.0, name.as_ptr().cast()) }?;
        // SAFETY: a function pointer as `T` is, of the type that the caller says.
        Some(unsafe {
            std::mem::transmute_copy::<unsafe extern "system" fn() -> isize, T>(&address)
        })
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: loaded by `open`, freed once.
        unsafe { FreeLibrary(self.0) };
    }
}

/// NVML started, and the first card.
pub(super) struct Card {
    device: Device,
    name: String,
    temperature: Temperature,
    utilization: UtilizationRates,
    memory: Option<MemoryInfo>,
    power: Option<PowerUsage>,
    shutdown: Control,
    /// Freed after NVML is shut down.
    _library: Library,
}

// SAFETY: NVML is thread-safe, and its module and device handles are good on any thread.
unsafe impl Send for Card {}

impl Card {
    fn load() -> Option<Card> {
        let library = Library::open()?;
        // SAFETY: each function is taken with the type that `nvml.h` declares.
        let (init, shutdown, by_index, temperature, utilization) = unsafe {
            (
                library.function::<Control>(c"nvmlInit_v2")?,
                library.function::<Control>(c"nvmlShutdown")?,
                library.function::<HandleByIndex>(c"nvmlDeviceGetHandleByIndex_v2")?,
                library.function::<Temperature>(c"nvmlDeviceGetTemperature")?,
                library.function::<UtilizationRates>(c"nvmlDeviceGetUtilizationRates")?,
            )
        };
        // SAFETY: as above.
        let (name_of, memory, power) = unsafe {
            (
                library.function::<DeviceName>(c"nvmlDeviceGetName"),
                library.function::<MemoryInfo>(c"nvmlDeviceGetMemoryInfo"),
                library.function::<PowerUsage>(c"nvmlDeviceGetPowerUsage"),
            )
        };
        // SAFETY: NVML is started before any other call.
        if unsafe { init() } != SUCCESS {
            return None;
        }
        // From here on, dropping the card shuts NVML down.
        let mut card = Card {
            device: std::ptr::null_mut(),
            name: "NVIDIA GPU".to_string(),
            temperature,
            utilization,
            memory,
            power,
            shutdown,
            _library: library,
        };
        // SAFETY: a place for the handle of the first card.
        if unsafe { by_index(0, &mut card.device) } != SUCCESS || card.device.is_null() {
            return None;
        }
        if let Some(name_of) = name_of {
            let mut name = [0u8; 96];
            // SAFETY: the buffer and its length.
            if unsafe { name_of(card.device, name.as_mut_ptr(), name.len() as u32) } == SUCCESS
                && let Ok(name) = CStr::from_bytes_until_nul(&name)
            {
                card.name = short_name(&name.to_string_lossy());
            }
        }
        Some(card)
    }

    /// None once the card stops answering.
    fn read(&self) -> Option<Gpu> {
        let mut temperature = 0;
        // SAFETY: the card's handle and a place for the answer, here and below.
        let told = unsafe { (self.temperature)(self.device, TEMPERATURE_GPU, &mut temperature) };
        if told != SUCCESS {
            return None;
        }
        let mut busy = Utilization::default();
        if unsafe { (self.utilization)(self.device, &mut busy) } != SUCCESS {
            busy = Utilization::default();
        }
        // What a card does not tell stays zero.
        let memory = self
            .memory
            .and_then(|read| {
                let mut memory = Memory::default();
                (unsafe { read(self.device, &mut memory) } == SUCCESS).then_some(memory)
            })
            .unwrap_or_default();
        let milliwatts = self
            .power
            .and_then(|read| {
                let mut milliwatts = 0;
                (unsafe { read(self.device, &mut milliwatts) } == SUCCESS).then_some(milliwatts)
            })
            .unwrap_or(0);
        Some(Gpu {
            name: self.name.clone(),
            temp_c: temperature as f32,
            load: busy.gpu.min(100) as f32 / 100.0,
            watts: milliwatts as f32 / 1000.0,
            vram_used: memory.used,
            vram_total: memory.total,
        })
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        // SAFETY: NVML was started, and is shut down once, before the library is freed.
        unsafe { (self.shutdown)() };
    }
}

#[cfg(test)]
mod tests {
    use super::hybrid;

    #[test]
    fn only_an_nvidia_card_beside_another_chip_may_sleep() {
        let intel = (7, r"PCI\VEN_8086&DEV_9A49&SUBSYS_0000".to_string());
        let nvidia = (9, r"PCI\VEN_10DE&DEV_1FBC&SUBSYS_0000".to_string());
        let basic = (11, r"ROOT\BasicDisplay".to_string());
        assert_eq!(hybrid(&[intel.clone(), nvidia.clone()]), [9]);
        assert!(hybrid(&[nvidia, basic]).is_empty());
        assert!(hybrid(&[intel]).is_empty());
    }
}
