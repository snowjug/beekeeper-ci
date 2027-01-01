//! The stop codes of blue screens that the doctor has plain words for (`shared/hive/doctor/stopcodes.ts`): a closed
//! table written here, so that what is said of a code is never what a record of the log said.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Cause {
    Driver,
    Memory,
    Disk,
    Video,
    Power,
    Hardware,
    System,
}

pub(super) struct StopCode {
    code: u32,
    /// As Microsoft documents it.
    pub name: &'static str,
    pub cause: Cause,
    pub words: &'static str,
}

/// What to try first.
pub(super) fn advice(cause: Cause) -> &'static str {
    match cause {
        Cause::Driver => {
            "Update the drivers that were installed or changed just before the first blue screen (the graphics, network and storage drivers first), from Windows Update or from the maker of the PC; if it began after an update, uninstall that update."
        }
        Cause::Memory => {
            "Run the Windows Memory Diagnostic (search for it in the Start menu) and, if it finds a fault, replace the memory module; remove any memory overclock (XMP or EXPO) in the BIOS while testing."
        }
        Cause::Disk => {
            "Back up your files first. Then check the drive (chkdsk, and the health report of the maker of the drive), and check that its cable or slot is firm."
        }
        Cause::Video => {
            "Install the latest driver for the graphics card from its maker, using the clean install option; check the temperature of the card and remove any overclock."
        }
        Cause::Power => {
            "Update the drivers of the chipset, storage and network, and turn off fast startup; if it happens when the PC sleeps or wakes, update its BIOS."
        }
        Cause::Hardware => {
            "Remove any overclock, check that the processor and the graphics card stay cool, update the BIOS, and test the memory; if it goes on, the hardware may be faulty."
        }
        Cause::System => {
            "Run \"sfc /scannow\" and then \"DISM /Online /Cleanup-Image /RestoreHealth\" in an administrator terminal to repair the files of Windows; if it goes on, back up your files and reset Windows."
        }
    }
}

const fn entry(code: u32, name: &'static str, cause: Cause, words: &'static str) -> StopCode {
    StopCode {
        code,
        name,
        cause,
        words,
    }
}

const STOP_CODES: &[StopCode] = &[
    entry(
        0x0a,
        "IRQL_NOT_LESS_OR_EQUAL",
        Cause::Driver,
        "A driver, or a piece of hardware, used memory in a way that it must not. A faulty or out-of-date driver is the usual cause, and bad memory sometimes.",
    ),
    entry(
        0x1a,
        "MEMORY_MANAGEMENT",
        Cause::Memory,
        "Windows found a serious fault in how the memory is handled. Faulty memory is the usual cause, and a faulty driver sometimes.",
    ),
    entry(
        0x1e,
        "KMODE_EXCEPTION_NOT_HANDLED",
        Cause::Driver,
        "A driver, or a part of Windows, hit an error that it could not recover from. A faulty driver is the usual cause.",
    ),
    entry(
        0x3b,
        "SYSTEM_SERVICE_EXCEPTION",
        Cause::Driver,
        "A driver, or something that runs in the core of Windows, hit an error that it could not recover from. A faulty driver (often a graphics driver) or damaged system files are the usual causes.",
    ),
    entry(
        0x50,
        "PAGE_FAULT_IN_NONPAGED_AREA",
        Cause::Memory,
        "Windows looked for something in memory that was not there. Faulty memory, a faulty driver or damaged files on the drive are the usual causes.",
    ),
    entry(
        0x7a,
        "KERNEL_DATA_INPAGE_ERROR",
        Cause::Disk,
        "Windows could not read data that it needed from the drive into memory. A failing drive, a loose cable or slot, or faulty memory are the usual causes.",
    ),
    entry(
        0x7b,
        "INACCESSIBLE_BOOT_DEVICE",
        Cause::Disk,
        "Windows lost access to the drive that it starts from. A storage driver or controller setting that changed (in the BIOS, for one), or a failing drive, are the usual causes.",
    ),
    entry(
        0x7e,
        "SYSTEM_THREAD_EXCEPTION_NOT_HANDLED",
        Cause::Driver,
        "A driver, or something that runs in the core of Windows, hit an error that it could not recover from. A faulty or out-of-date driver is the usual cause.",
    ),
    entry(
        0x7f,
        "UNEXPECTED_KERNEL_MODE_TRAP",
        Cause::Hardware,
        "The processor met a fault that Windows could not handle. Faulty or overclocked memory, overheating, or a faulty driver are the usual causes.",
    ),
    entry(
        0x9c,
        "MACHINE_CHECK_EXCEPTION",
        Cause::Hardware,
        "The processor reported a hardware error that could not be corrected. Overheating, an overclock, a failing processor or faulty memory are the usual causes.",
    ),
    entry(
        0x9f,
        "DRIVER_POWER_STATE_FAILURE",
        Cause::Power,
        "A driver did not answer when the PC went to sleep, woke up or shut down. An out-of-date driver (storage, network, graphics) or a power setting is the usual cause.",
    ),
    entry(
        0xbe,
        "ATTEMPTED_WRITE_TO_READONLY_MEMORY",
        Cause::Driver,
        "A driver tried to write to memory that it may only read. A faulty or out-of-date driver is the usual cause.",
    ),
    entry(
        0xc2,
        "BAD_POOL_CALLER",
        Cause::Driver,
        "A program or a driver asked Windows for memory in a way that is not allowed. A faulty or out-of-date driver is the usual cause.",
    ),
    entry(
        0xd1,
        "DRIVER_IRQL_NOT_LESS_OR_EQUAL",
        Cause::Driver,
        "A driver used memory in a way that it must not. A faulty or out-of-date driver (network, graphics and storage drivers most often) is the usual cause.",
    ),
    entry(
        0xea,
        "THREAD_STUCK_IN_DEVICE_DRIVER",
        Cause::Video,
        "A driver, most often the graphics driver, got stuck and the screen froze. An out-of-date graphics driver, or a graphics card that is too hot or faulty, is the usual cause.",
    ),
    entry(
        0xef,
        "CRITICAL_PROCESS_DIED",
        Cause::System,
        "A part of Windows that it cannot run without ended. Damaged system files, a failing drive or a faulty driver are the usual causes.",
    ),
    entry(
        0xf4,
        "CRITICAL_OBJECT_TERMINATION",
        Cause::Disk,
        "A part of Windows that it cannot run without was ended, most often because the drive that it runs from stopped answering. A failing drive, or a loose cable or slot, are the usual causes.",
    ),
    entry(
        0x101,
        "CLOCK_WATCHDOG_TIMEOUT",
        Cause::Hardware,
        "One of the processors did not answer in time. An overclock, overheating, out-of-date firmware or a faulty processor are the usual causes.",
    ),
    entry(
        0x109,
        "CRITICAL_STRUCTURE_CORRUPTION",
        Cause::Hardware,
        "Windows found that a part of its own code or data was changed in memory. Faulty memory or a faulty driver are the usual causes.",
    ),
    entry(
        0x116,
        "VIDEO_TDR_FAILURE",
        Cause::Video,
        "The graphics driver stopped answering and could not recover. An out-of-date graphics driver, overheating or an overclock of the graphics card are the usual causes.",
    ),
    entry(
        0x119,
        "VIDEO_SCHEDULER_INTERNAL_ERROR",
        Cause::Video,
        "The graphics system found a fault in itself. A faulty or out-of-date graphics driver, or a faulty graphics card, are the usual causes.",
    ),
    entry(
        0x124,
        "WHEA_UNCORRECTABLE_ERROR",
        Cause::Hardware,
        "The hardware reported a fatal error that could not be corrected (the processor, the memory, a drive or the main board). Overheating, an overclock or failing hardware are the usual causes.",
    ),
    entry(
        0x133,
        "DPC_WATCHDOG_VIOLATION",
        Cause::Driver,
        "A driver took too long to do its work. An out-of-date driver or firmware, most often of a drive (an SSD, for one), is the usual cause.",
    ),
    entry(
        0x139,
        "KERNEL_SECURITY_CHECK_FAILURE",
        Cause::Driver,
        "Windows found that something in memory had been damaged. A faulty driver, or faulty memory, are the usual causes.",
    ),
    entry(
        0x13a,
        "KERNEL_MODE_HEAP_CORRUPTION",
        Cause::Driver,
        "A driver damaged the memory that Windows uses for itself. A faulty or out-of-date driver is the usual cause.",
    ),
];

pub(super) fn known(code: u32) -> Option<&'static StopCode> {
    STOP_CODES.iter().find(|known| known.code == code)
}

/// The "0x" and hex digits at the very start of the first value of a blue screen's record: nothing after them is read.
pub(super) fn code_of(value: &str) -> Option<u32> {
    let digits = value.trim_start().strip_prefix("0x")?;
    let end = digits
        .find(|c: char| !c.is_ascii_hexdigit())
        .unwrap_or(digits.len());
    let more = digits[end..].starts_with(|c: char| c.is_ascii_alphanumeric());
    if !(1..=8).contains(&end) || more {
        return None;
    }
    u32::from_str_radix(&digits[..end], 16).ok()
}
