//! The brightness of a laptop's panel through WMI (`brightness.ps1`, with no PowerShell to start). A desktop monitor has
//! no instance of the WMI classes: it is unsupported there.

use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use beekeeper_core::actions::{ErrorKind, SystemError};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoSetProxyBlanket, EOAC_NONE,
    RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::{
    VARENUM, VARIANT, VT_I4, VT_UI1, VariantClear, VariantToInt32,
};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_GENERIC_FLAG_TYPE, WBEM_INFINITE, WbemLocator,
};
use windows::core::{BSTR, PCWSTR, w};

use crate::process::{Gate, bounded};
use crate::windows_com::Com;

/// The longest that WMI may take for one request.
const TIMEOUT: Duration = Duration::from_secs(10);
/// Set while a thread of `bounded` talks to WMI.
static RUNNING: AtomicBool = AtomicBool::new(false);

/// The panel's brightness, and None where no display has software brightness.
pub(crate) fn get() -> Result<Option<u8>, SystemError> {
    bounded(&RUNNING, Instant::now() + TIMEOUT, |_| {
        let _com = Com::new(COINIT_MULTITHREADED);
        Ok(current(&connect()?))
    })
}

/// Sets it, and says what it is then (a panel may snap to the nearest level that it has). WMI runs on a thread of its
/// own: a provider that never answers leaves it there, and it sets nothing once the request was given up.
pub(crate) fn set(percent: u8) -> Result<u8, SystemError> {
    bounded(&RUNNING, Instant::now() + TIMEOUT, move |gate| {
        let _com = Com::new(COINIT_MULTITHREADED);
        set_now(percent, gate)
    })
}

fn set_now(percent: u8, gate: &Gate) -> Result<u8, SystemError> {
    let services = connect()?;
    let unsupported = || crate::unsupported("This display does not support brightness control.");
    let panels = instances(&services, "WmiMonitorBrightnessMethods").unwrap_or_default();
    if panels.is_empty() {
        return Err(unsupported());
    }
    for panel in panels {
        let (path, parameters) = prepare(&services, &panel, percent).map_err(failed)?;
        // Looking for the panel took a while: nothing is set for a request that was stopped meanwhile.
        gate.check()?;
        set_one(&services, &path, &parameters).map_err(failed)?;
    }
    let level = current(&services).ok_or_else(unsupported)?;
    if level == percent {
        return Ok(level);
    }
    std::thread::sleep(Duration::from_millis(80));
    current(&services).ok_or_else(unsupported)
}

fn failed(error: windows::core::Error) -> SystemError {
    SystemError::new(
        ErrorKind::Failed,
        format!("Windows refused: {}", error.message()),
    )
}

fn connect() -> Result<IWbemServices, SystemError> {
    // SAFETY: COM is initialized on this thread; the strings live through the calls.
    unsafe {
        let locator: IWbemLocator =
            CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).map_err(failed)?;
        let empty = BSTR::new();
        let services = locator
            .ConnectServer(
                &BSTR::from("root\\wmi"),
                &empty,
                &empty,
                &empty,
                0,
                &empty,
                None,
            )
            .map_err(failed)?;
        CoSetProxyBlanket(
            &services,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            PCWSTR::null(),
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )
        .map_err(failed)?;
        Ok(services)
    }
}

/// The instances of a class of `root\wmi`; an error where the class is not there.
fn instances(
    services: &IWbemServices,
    class: &str,
) -> windows::core::Result<Vec<IWbemClassObject>> {
    let query = BSTR::from(format!("SELECT * FROM {class}"));
    let flags = WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_FORWARD_ONLY.0 | WBEM_FLAG_RETURN_IMMEDIATELY.0);
    // SAFETY: the services are connected; `Next` writes at most the one slot that it is given.
    unsafe {
        let found = services.ExecQuery(&BSTR::from("WQL"), &query, flags, None)?;
        let mut all = Vec::new();
        loop {
            let mut one = [None];
            let mut count = 0;
            found.Next(WBEM_INFINITE, &mut one, &mut count).ok()?;
            match one[0].take() {
                Some(object) if count == 1 => all.push(object),
                _ => return Ok(all),
            }
        }
    }
}

/// A property of an object, read with `read`.
fn property<T>(
    object: &IWbemClassObject,
    name: PCWSTR,
    read: impl FnOnce(&VARIANT) -> windows::core::Result<T>,
) -> windows::core::Result<T> {
    let mut value = VARIANT::default();
    // SAFETY: the value is written by `Get`, read, and then cleared.
    unsafe {
        object.Get(name, 0, &mut value, None, None)?;
        let read = read(&value);
        let _ = VariantClear(&mut value);
        read
    }
}

fn current(services: &IWbemServices) -> Option<u8> {
    let panel = instances(services, "WmiMonitorBrightness")
        .ok()?
        .into_iter()
        .next()?;
    let level = property(&panel, w!("CurrentBrightness"), |value| {
        // SAFETY: a value that `Get` wrote.
        unsafe { VariantToInt32(value) }
    })
    .ok()?;
    Some(level.clamp(0, 100) as u8)
}

/// The panel's `WmiSetBrightness` and its parameters, ready to be run.
fn prepare(
    services: &IWbemServices,
    panel: &IWbemClassObject,
    percent: u8,
) -> windows::core::Result<(BSTR, IWbemClassObject)> {
    let path = property(panel, w!("__PATH"), |value| {
        // SAFETY: the path is a string, which the union holds as a BSTR.
        Ok(unsafe { BSTR::clone(&value.Anonymous.Anonymous.Anonymous.bstrVal) })
    })?;
    // SAFETY: COM calls with strings and objects that live through them; the parameters are written before they are
    // passed.
    unsafe {
        let mut class = None;
        services.GetObject(
            &BSTR::from("WmiMonitorBrightnessMethods"),
            WBEM_GENERIC_FLAG_TYPE(0),
            None,
            Some(&mut class),
            None,
        )?;
        let class = class.ok_or_else(windows::core::Error::empty)?;
        let mut signature = None;
        class.GetMethod(
            w!("WmiSetBrightness"),
            0,
            &mut signature,
            std::ptr::null_mut(),
        )?;
        let parameters = signature
            .ok_or_else(windows::core::Error::empty)?
            .SpawnInstance(0)?;
        // "Timeout" is a uint32, "Brightness" a uint8.
        let timeout = number(VT_I4, 1);
        parameters.Put(w!("Timeout"), 0, &timeout, 0)?;
        let brightness = number(VT_UI1, i32::from(percent.min(100)));
        parameters.Put(w!("Brightness"), 0, &brightness, 0)?;
        Ok((path, parameters))
    }
}

fn set_one(
    services: &IWbemServices,
    path: &BSTR,
    parameters: &IWbemClassObject,
) -> windows::core::Result<()> {
    // SAFETY: a COM call with strings and objects that live through it.
    unsafe {
        services.ExecMethod(
            path,
            &BSTR::from("WmiSetBrightness"),
            WBEM_GENERIC_FLAG_TYPE(0),
            None,
            parameters,
            None,
            None,
        )
    }
}

/// A number of the type that WMI expects; it holds nothing to free.
fn number(kind: VARENUM, value: i32) -> VARIANT {
    let mut variant = VARIANT::default();
    // SAFETY: a zeroed variant, whose type and value are written together.
    unsafe {
        let inner = &mut *variant.Anonymous.Anonymous;
        inner.vt = kind;
        if kind == VT_UI1 {
            inner.Anonymous.bVal = value as u8;
        } else {
            inner.Anonymous.lVal = value;
        }
    }
    variant
}
