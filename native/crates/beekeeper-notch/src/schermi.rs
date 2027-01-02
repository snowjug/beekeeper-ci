//! Su quale schermo sta il notch: quello principale, uno scelto, o quello dove si trova il mouse.
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
    DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes,
    QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, TRUE};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWINDOWATTRIBUTE, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW,
    HDC, HMONITOR, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MONITORINFOEXW,
    MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, EnumWindows, GWL_EXSTYLE, GetClassNameW, GetClipCursor,
    GetCursorInfo, GetCursorPos, GetWindowLongW, GetWindowTextLengthW, GetWindowThreadProcessId,
    IsIconic, IsWindowVisible, IsZoomed, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};
use windows::core::{BOOL, PCWSTR};

use crate::view::OtherWindows;

/// Nelle impostazioni: vuoto = principale, questo = segue il mouse, altrimenti il nome che Windows dà allo schermo.
pub const MOUSE: &str = "mouse";
const MONITORINFOF_PRIMARY: u32 = 1;

#[derive(Clone, Debug, PartialEq)]
pub struct Schermo {
    /// Resta lo stesso anche dopo averlo staccato e riattaccato
    pub id: String,
    pub nome: String,
    /// "\\.\DISPLAY1"
    sorgente: String,
    pub area: RECT,
    pub principale: bool,
    h: isize,
}

/// Dove sta il notch adesso.
static ATTUALE: AtomicIsize = AtomicIsize::new(0);

fn testo(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}

fn largo(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Per ogni sorgente: nome del modello e identificativo.
fn nomi() -> Vec<(String, String, String)> {
    unsafe {
        let (mut np, mut nm) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).is_err() {
            return Vec::new();
        }
        let (mut p, mut m) = (
            vec![Default::default(); np as usize],
            vec![Default::default(); nm as usize],
        );
        if QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut np,
            p.as_mut_ptr(),
            &mut nm,
            m.as_mut_ptr(),
            None,
        )
        .is_err()
        {
            return Vec::new();
        }
        p[..np as usize]
            .iter()
            .filter_map(|p| {
                let mut s = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                    header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                        size: std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                        adapterId: p.sourceInfo.adapterId,
                        id: p.sourceInfo.id,
                    },
                    ..Default::default()
                };
                let mut t = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                    header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                        size: std::mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                        adapterId: p.targetInfo.adapterId,
                        id: p.targetInfo.id,
                    },
                    ..Default::default()
                };
                let ok = DisplayConfigGetDeviceInfo(&mut s.header) == 0
                    && DisplayConfigGetDeviceInfo(&mut t.header) == 0;
                ok.then(|| {
                    (
                        testo(&s.viewGdiDeviceName),
                        testo(&t.monitorFriendlyDeviceName),
                        testo(&t.monitorDevicePath),
                    )
                })
            })
            .collect()
    }
}

/// Il principale per primo, poi gli altri da sinistra a destra.
pub fn tutti() -> Vec<Schermo> {
    unsafe extern "system" fn uno(h: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        let mut i = MONITORINFOEXW {
            monitorInfo: MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFOEXW>() as u32,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            if GetMonitorInfoW(h, &mut i as *mut _ as *mut MONITORINFO).as_bool() {
                let sorgente = testo(&i.szDevice);
                (*(l.0 as *mut Vec<Schermo>)).push(Schermo {
                    id: sorgente.clone(),
                    nome: String::new(),
                    sorgente,
                    area: i.monitorInfo.rcMonitor,
                    principale: i.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
                    h: h.0 as isize,
                });
            }
        }
        TRUE
    }
    let mut v: Vec<Schermo> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(uno), LPARAM(&mut v as *mut _ as isize));
    }
    for (sorgente, nome, id) in nomi() {
        if let Some(s) = v.iter_mut().find(|s| s.sorgente == sorgente) {
            s.nome = nome;
            if !id.is_empty() {
                s.id = id;
            }
        }
    }
    in_ordine(&mut v);
    v
}

fn in_ordine(v: &mut [Schermo]) {
    v.sort_by_key(|s| (!s.principale, s.area.left, s.area.top));
}

fn sotto_al_mouse() -> isize {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
        MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY).0 as isize
    }
}

/// Quello scelto; se è stato staccato, il principale.
fn scegli<'a>(v: &'a [Schermo], scelta: &str, mouse: isize) -> Option<&'a Schermo> {
    v.iter()
        .find(|s| {
            if scelta == MOUSE {
                s.h == mouse
            } else {
                // By its stable id, or its model's name (as typed in the settings)
                !scelta.is_empty() && (s.id == scelta || s.nome == scelta)
            }
        })
        .or(v.first())
}

/// Sceglie lo schermo e se lo segna. Restituisce dove sta e quanto ingrandisce Windows.
pub fn prendi(scelta: &str) -> (RECT, u32) {
    let v = tutti();
    let Some(s) = scegli(&v, scelta, sotto_al_mouse()) else {
        return (
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            96,
        );
    };
    ATTUALE.store(s.h, Ordering::Relaxed);
    (s.area, dpi(s.h))
}

/// Il mouse è passato su un altro schermo?
pub fn mouse_altrove() -> bool {
    sotto_al_mouse() != ATTUALE.load(Ordering::Relaxed)
}

/// Il mouse è su un altro schermo, contro il bordo in alto al centro: lì ci si va solo per il notch.
pub fn lo_cerca() -> bool {
    let mut p = POINT::default();
    let mut i = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let _ = GetCursorPos(&mut p);
        let h = MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY);
        h.0 as isize != ATTUALE.load(Ordering::Relaxed)
            && GetMonitorInfoW(h, &mut i).as_bool()
            && al_posto_del_notch(p, i.rcMonitor, dpi(h.0 as isize))
    }
}

/// Il mouse spinge contro il bordo, dove starebbe il notch. Se il puntatore è nascosto non lo sta usando nessuno.
pub fn lo_chiama() -> bool {
    let mut c = CURSORINFO {
        cbSize: std::mem::size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    let mut i = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        GetCursorInfo(&mut c).is_ok()
            && c.flags.0 & CURSOR_SHOWING.0 != 0
            && GetMonitorInfoW(attuale(), &mut i).as_bool()
            && c.ptScreenPos.y < i.rcMonitor.top + 3
            && al_posto_del_notch(c.ptScreenPos, i.rcMonitor, dpi_attuale())
    }
}

/// A mouse button is held: at the edge for a tab or to move a window, not for the notch.
pub fn preme() -> bool {
    [VK_LBUTTON, VK_RBUTTON]
        .iter()
        .any(|t| unsafe { GetAsyncKeyState(t.0 as i32) } < 0)
}

fn dal_desktop<T: Default>(h: HWND, cosa: DWMWINDOWATTRIBUTE) -> Option<T> {
    let mut v = T::default();
    let size = std::mem::size_of::<T>() as u32;
    unsafe { DwmGetWindowAttribute(h, cosa, std::ptr::from_mut(&mut v).cast(), size).ok()? };
    Some(v)
}

/// The window on the notch's monitor to step aside for, if there is one. Ours don't count, nor the taskbar and the
/// system's own surfaces (LiquidNotch 1.7.0, src/schermi.rs).
pub fn ingombro(quando: OtherWindows) -> Option<HWND> {
    struct Cerca {
        quando: OtherWindows,
        schermo: HMONITOR,
        info: MONITORINFO,
        dpi: u32,
        trovata: Option<HWND>,
    }
    unsafe extern "system" fn ognuna(h: HWND, l: LPARAM) -> BOOL {
        // SAFETY: `l` is the search of the call below, which outlives the enumeration.
        let c = unsafe { &mut *(l.0 as *mut Cerca) };
        unsafe {
            // Tool windows, drawings on top of the screen and those that never take the focus are nobody's windows
            let strana = GetWindowLongW(h, GWL_EXSTYLE) as u32
                & (WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE).0
                != 0;
            if !IsWindowVisible(h).as_bool()
                || IsIconic(h).as_bool()
                || strana
                || MonitorFromWindow(h, MONITOR_DEFAULTTONULL) != c.schermo
            {
                return TRUE;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let mut classe = [0u16; 64];
            let n = GetClassNameW(h, &mut classe).max(0) as usize;
            let di_windows = matches!(
                String::from_utf16_lossy(&classe[..n]).as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "XamlExplorerHostIslandWindow"
            );
            if pid == std::process::id() || GetWindowTextLengthW(h) == 0 || di_windows {
                return TRUE;
            }
            // Suspended apps and those of another virtual desktop count as open, but are not seen
            if dal_desktop::<u32>(h, DWMWA_CLOAKED).unwrap_or(0) != 0 {
                return TRUE;
            }
            let Some(q) = dal_desktop::<RECT>(h, DWMWA_EXTENDED_FRAME_BOUNDS) else {
                return TRUE;
            };
            let there = match c.quando {
                OtherWindows::Visible => false,
                OtherWindows::StepAside => {
                    IsZoomed(h).as_bool() || gli_arriva_sotto(q, c.info.rcWork, c.dpi)
                }
                OtherWindows::DesktopOnly => q.right - q.left > 60 && q.bottom - q.top > 60,
            };
            c.trovata = there.then_some(h);
        }
        BOOL::from(c.trovata.is_none())
    }
    if quando == OtherWindows::Visible {
        return None;
    }
    let mut c = Cerca {
        quando,
        schermo: attuale(),
        info: MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        },
        dpi: dpi_attuale(),
        trovata: None,
    };
    unsafe {
        if GetMonitorInfoW(c.schermo, &mut c.info).as_bool() {
            // Stopping early is an error for Windows
            let _ = EnumWindows(Some(ognuna), LPARAM(std::ptr::from_mut(&mut c) as isize));
        }
    }
    c.trovata
}

/// Snapped beside or resting at the top: its edge is where the notch is.
fn gli_arriva_sotto(q: RECT, lavoro: RECT, dpi: u32) -> bool {
    let k = |v: i32| v * dpi as i32 / 96;
    let mezzo = (lavoro.left + lavoro.right) / 2;
    q.top <= lavoro.top + k(4)
        && q.bottom - q.top > k(200)
        && q.left < mezzo + k(90)
        && q.right > mezzo - k(90)
}

/// Un gioco si tiene il puntatore: nascosto, o chiuso in una zona da cui al notch non si arriva.
// For the summon shortcut (NOTCH-PARITY G20), which is not wired yet.
#[allow(dead_code)]
pub fn mouse_prigioniero() -> bool {
    let mut c = CURSORINFO {
        cbSize: std::mem::size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    let mut i = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let mut z = RECT::default();
    unsafe {
        let nascosto = GetCursorInfo(&mut c).is_ok()
            && (c.flags.0 & CURSOR_SHOWING.0 == 0 || c.hCursor.is_invalid());
        let chiuso = GetClipCursor(&mut z).is_ok()
            && GetMonitorInfoW(attuale(), &mut i).as_bool()
            && !ci_arriva(z, i.rcMonitor);
        nascosto || chiuso
    }
}

/// Da questa zona si può toccare il bordo in alto al centro?
fn ci_arriva(z: RECT, a: RECT) -> bool {
    let mezzo = (a.left + a.right) / 2;
    z.top <= a.top && z.left < mezzo - 100 && z.right > mezzo + 100 && z.bottom > a.top + 100
}

fn al_posto_del_notch(p: POINT, a: RECT, dpi: u32) -> bool {
    let k = |v: i32| v * dpi as i32 / 96;
    (a.top..a.top + k(8)).contains(&p.y) && (p.x - (a.left + a.right) / 2).abs() <= k(180)
}

/// Where the notch's screen is and how much Windows enlarges it; the screen it stands on stays as it is.
pub fn del_notch() -> Option<(RECT, u32)> {
    let h = attuale();
    let mut i = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: a monitor's handle and a struct that says its size.
    unsafe { GetMonitorInfoW(h, &mut i) }
        .as_bool()
        .then(|| (i.rcMonitor, dpi(h.0 as isize)))
}

pub fn attuale() -> HMONITOR {
    match ATTUALE.load(Ordering::Relaxed) {
        0 => unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) },
        h => HMONITOR(h as *mut _),
    }
}

fn dpi(h: isize) -> u32 {
    let (mut x, mut y) = (96, 96);
    unsafe {
        let _ = GetDpiForMonitor(HMONITOR(h as *mut _), MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x.max(96)
}

pub fn dpi_attuale() -> u32 {
    dpi(attuale().0 as isize)
}

/// Quante volte al secondo si aggiorna lo schermo del notch.
pub fn hertz() -> u32 {
    let mut i = MONITORINFOEXW {
        monitorInfo: MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFOEXW>() as u32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut dm = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    unsafe {
        let nome = GetMonitorInfoW(attuale(), &mut i as *mut _ as *mut MONITORINFO)
            .as_bool()
            .then(|| largo(&testo(&i.szDevice)));
        let chi = nome.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr()));
        if EnumDisplaySettingsW(chi, ENUM_CURRENT_SETTINGS, &mut dm).as_bool() {
            dm.dmDisplayFrequency
        } else {
            60
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(id: &str, left: i32, principale: bool, h: isize) -> Schermo {
        Schermo {
            id: id.into(),
            nome: id.into(),
            sorgente: id.into(),
            area: RECT {
                left,
                top: 0,
                right: left + 1920,
                bottom: 1080,
            },
            principale,
            h,
        }
    }

    #[test]
    fn il_bordo_in_alto_chiama_il_notch() {
        let a = RECT {
            left: -1920,
            top: 200,
            right: 0,
            bottom: 1280,
        };
        let si = |x, y, dpi| al_posto_del_notch(POINT { x, y }, a, dpi);
        assert!(si(-960, 200, 96) && si(-960 + 180, 207, 96));
        assert!(!si(-960, 208, 96) && !si(-960 + 181, 200, 96) && !si(-960, 199, 96));
        assert!(
            si(-960 + 270, 211, 144),
            "su uno schermo ingrandito la zona cresce"
        );
    }

    #[test]
    fn capisce_se_il_gioco_tiene_il_mouse() {
        let a = RECT {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1440,
        };
        let z = |left, top, right, bottom| {
            ci_arriva(
                RECT {
                    left,
                    top,
                    right,
                    bottom,
                },
                a,
            )
        };
        assert!(z(0, 0, 2560, 1440) && z(-1920, 0, 2560, 1440));
        assert!(!z(1279, 719, 1281, 721) && !z(0, 30, 2560, 1440) && !z(0, 0, 800, 600));
    }

    #[test]
    fn si_scansa_solo_se_una_finestra_gli_arriva_sotto() {
        let lavoro = RECT {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1400,
        };
        let si = |left, top, right, bottom| {
            let q = RECT {
                left,
                top,
                right,
                bottom,
            };
            gli_arriva_sotto(q, lavoro, 96)
        };
        assert!(
            si(0, 0, 1280, 1400) && si(1280, 0, 2560, 1400),
            "snapped halves"
        );
        assert!(
            !si(0, 0, 853, 1400) && !si(1707, 0, 2560, 1400),
            "thirds leave room"
        );
        assert!(!si(600, 40, 1900, 900) && !si(1000, 0, 1500, 40));
        // With the taskbar at the top, windows start below it
        let sotto = RECT { top: 48, ..lavoro };
        let q = RECT {
            left: 0,
            top: 48,
            right: 1280,
            bottom: 1440,
        };
        assert!(gli_arriva_sotto(q, sotto, 96));
        assert!(ingombro(OtherWindows::Visible).is_none());
    }

    #[test]
    fn sceglie_lo_schermo() {
        let mut v = vec![
            s("destra", 2560, false, 3),
            s("sinistra", -1920, false, 1),
            s("mio", 0, true, 2),
        ];
        in_ordine(&mut v);
        assert_eq!(
            v.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            ["mio", "sinistra", "destra"]
        );
        let chi = |scelta: &str, mouse| scegli(&v, scelta, mouse).unwrap().id.clone();
        assert_eq!(
            [
                chi("", 1),
                chi("destra", 1),
                chi(MOUSE, 1),
                chi(MOUSE, 99),
                chi("staccato", 1)
            ],
            ["mio", "destra", "sinistra", "mio", "mio"]
        );
        assert!(scegli(&[], "", 0).is_none());
    }

    #[test]
    fn trova_gli_schermi_veri() {
        let v = tutti();
        println!("{v:?} {} Hz", hertz());
        assert!(
            v.first()
                .is_some_and(|s| s.principale && !s.id.is_empty() && s.area.right > s.area.left)
        );
        assert!((23..=1000).contains(&hertz()));
    }
}
