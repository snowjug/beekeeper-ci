//! Su quale schermo sta il notch: quello principale, uno scelto, o quello dove si trova il mouse.
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
    DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes,
    QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::{LPARAM, POINT, RECT, TRUE};
use windows::Win32::Graphics::Gdi::{
    DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW,
    HDC, HMONITOR, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MONITORINFOEXW, MonitorFromPoint,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, GetClipCursor, GetCursorInfo, GetCursorPos,
};
use windows::core::{BOOL, PCWSTR};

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

/// Il mouse spinge contro il bordo, dove starebbe il notch, e non sta trascinando niente. Se il puntatore è nascosto non lo sta usando nessuno.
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
        let premuto = [VK_LBUTTON, VK_RBUTTON]
            .iter()
            .any(|t| GetAsyncKeyState(t.0 as i32) < 0);
        !premuto
            && GetCursorInfo(&mut c).is_ok()
            && c.flags.0 & CURSOR_SHOWING.0 != 0
            && GetMonitorInfoW(attuale(), &mut i).as_bool()
            && c.ptScreenPos.y < i.rcMonitor.top + 3
            && al_posto_del_notch(c.ptScreenPos, i.rcMonitor, dpi_attuale())
    }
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
