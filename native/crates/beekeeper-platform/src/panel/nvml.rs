// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! An NVIDIA card's readings through NVML (`monitors.rs`), loaded while the app runs: a PC without one has no
//! `nvml.dll`, and nothing links to it.

use std::ffi::{CStr, c_void};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::time::{Duration, Instant};

use beekeeper_core::panel::Gpu;
use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};

const SUCCESS: u32 = 0;
/// `NVML_TEMPERATURE_GPU`.
const TEMPERATURE_GPU: u32 = 0;
/// After a card stopped answering (as while its driver is updated), how long until NVML is loaded again.
const RETRY: Duration = Duration::from_secs(60);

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

/// Where NVML stands on this PC. Nothing is loaded before the first reading.
#[derive(Default)]
pub(super) enum Probe {
    #[default]
    Untried,
    Ready(Card),
    /// No NVML or no NVIDIA card: it is not looked for again.
    Absent,
    Lost(Instant),
}

impl Probe {
    /// The first card's readings.
    pub(super) fn read(&mut self) -> Option<Gpu> {
        match self {
            Probe::Untried => *self = Card::load().map_or(Probe::Absent, Probe::Ready),
            Probe::Lost(at) if at.elapsed() >= RETRY => {
                *self = Card::load().map_or_else(|| Probe::Lost(Instant::now()), Probe::Ready);
            }
            _ => {}
        }
        let Probe::Ready(card) = self else {
            return None;
        };
        let read = card.read();
        if read.is_none() {
            *self = Probe::Lost(Instant::now());
        }
        read
    }
}

/// A loaded DLL, freed when dropped.
struct Library(HMODULE);

impl Library {
    /// The driver puts `nvml.dll` in System32; older drivers put it in a folder of their own. Neither the app's folder
    /// nor the working folder is searched, so that no other `nvml.dll` is loaded.
    fn open() -> Option<Library> {
        let load = |path: &Path, flags| {
            let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
            // SAFETY: a path that ends with a nul.
            let module = unsafe { LoadLibraryExW(path.as_ptr(), std::ptr::null_mut(), flags) };
            (!module.is_null()).then(|| Library(module))
        };
        load(Path::new("nvml.dll"), LOAD_LIBRARY_SEARCH_SYSTEM32).or_else(|| {
            let programs = std::env::var_os("ProgramFiles")?;
            let old = Path::new(&programs).join(r"NVIDIA Corporation\NVSMI\nvml.dll");
            load(
                &old,
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        })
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

/// "RTX 5070" from "NVIDIA GeForce RTX 5070".
fn short_name(name: &str) -> String {
    let name = name.trim();
    ["NVIDIA GeForce ", "NVIDIA ", "GeForce "]
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix))
        .unwrap_or(name)
        .trim()
        .to_string()
}
