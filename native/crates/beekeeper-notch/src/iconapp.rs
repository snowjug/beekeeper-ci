// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! Icone vere delle app, chieste alla shell in un thread a parte e tenute in memoria.
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY, SIIGBF_RESIZETOFIT,
};
use windows::core::{HSTRING, PWSTR};

const LATO: i32 = 64;

/// BGRA premoltiplicato 64x64; None = la shell non ha un'icona.
pub type Icona = Option<Arc<Vec<u8>>>;
type Mappa = Arc<Mutex<HashMap<String, Option<Icona>>>>;

struct Archivio {
    mappa: Mappa,
    tx: Mutex<mpsc::Sender<String>>,
}

static ARCHIVIO: OnceLock<Archivio> = OnceLock::new();

pub const DIM: u32 = LATO as u32;

/// Oltre queste si riparte da capo: 16 KB l'una.
pub const QUANTE: usize = 256;

/// Un processo si riconosce dal suo programma: Windows ridà gli stessi numeri a programmi diversi, e lo stesso
/// programma ne ha tanti. Si richiede ogni tanto, perché il numero può essere passato a un altro.
pub fn vera(chiave: &str) -> Cow<'_, str> {
    thread_local!(static VISTI: RefCell<HashMap<u32, (String, Instant)>> = Default::default());
    let Some(pid) = chiave
        .strip_prefix("pid:")
        .and_then(|p| p.parse::<u32>().ok())
    else {
        return chiave.into();
    };
    VISTI.with(|v| {
        let mut v = v.borrow_mut();
        let ora = Instant::now();
        if let Some((k, q)) = v.get(&pid)
            && ora - *q < Duration::from_secs(3)
        {
            return k.clone().into();
        }
        v.retain(|_, (_, q)| ora - *q < Duration::from_secs(30));
        let k = percorso_processo(pid)
            .map(|p| format!("exe:{p}"))
            .unwrap_or_default();
        v.insert(pid, (k.clone(), ora));
        k.into()
    })
}

/// Only to find a program's icon; nothing else is read of the process.
fn percorso_processo(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut b = [0u16; 600];
        let mut n = b.len() as u32;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        r.ok()?;
        Some(String::from_utf16_lossy(&b[..n as usize]))
    }
}

/// Chiave: AppUserModelID, "logo:claude", "exe:C:\\..." oppure "file:C:\\..." (con l'anteprima, se c'è). None = non ancora pronta.
pub fn chiedi(chiave: &str) -> Option<Icona> {
    if chiave.is_empty() {
        // Nessun programma: resta il disegno
        return Some(None);
    }
    if let Some(p) = crate::loghi::pixel(chiave) {
        return Some(Some(Arc::new(p.to_vec())));
    }
    let a = ARCHIVIO.get_or_init(|| {
        let mappa: Mappa = Default::default();
        let (tx, rx) = mpsc::channel::<String>();
        let m = mappa.clone();
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            for k in rx {
                let ico = estrai(&percorso(&k), k.starts_with("file:"));
                if let Ok(mut g) = m.lock() {
                    g.insert(k, Some(ico));
                }
                crate::sveglia();
            }
        });
        Archivio {
            mappa,
            tx: Mutex::new(tx),
        }
    });
    let mut g = a.mappa.lock().ok()?;
    if let Some(v) = g.get(chiave) {
        return v.clone();
    }
    sfoltisci(&mut g);
    g.insert(chiave.to_string(), None);
    if let Ok(tx) = a.tx.lock() {
        let _ = tx.send(chiave.to_string());
    }
    None
}

/// Con l'archivio pieno restano solo le icone in arrivo: il thread sta per consegnarle.
fn sfoltisci(g: &mut HashMap<String, Option<Icona>>) {
    if g.len() >= QUANTE {
        g.retain(|_, v| v.is_none());
    }
}

fn percorso(k: &str) -> String {
    if let Some(f) = k.strip_prefix("file:").or(k.strip_prefix("exe:")) {
        return f.to_string();
    }
    // Defender firma le notifiche con un nome che non corrisponde a nessuna app
    let k = if k.starts_with("Windows.Defender") {
        "Microsoft.SecHealthUI_8wekyb3d8bbwe!SecHealthUI"
    } else {
        k
    };
    format!("shell:AppsFolder\\{k}")
}

fn estrai(p: &str, anteprima: bool) -> Icona {
    unsafe {
        let f: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(p), None).ok()?;
        let bmp = f
            .GetImage(
                SIZE { cx: LATO, cy: LATO },
                if anteprima {
                    SIIGBF_RESIZETOFIT
                } else {
                    SIIGBF_ICONONLY
                },
            )
            .ok()?;
        // Le anteprime tengono le proporzioni: possono essere più strette o più basse del quadrato
        let mut info = BITMAP::default();
        GetObjectW(
            bmp.into(),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut info as *mut _ as *mut _),
        );
        let (bw, bh) = (
            info.bmWidth.clamp(1, LATO),
            info.bmHeight.abs().clamp(1, LATO),
        );
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: bw,
                biHeight: -bh,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut px = vec![0u8; (bw * bh * 4) as usize];
        let dc = GetDC(None);
        let righe = GetDIBits(
            dc,
            bmp,
            0,
            bh as u32,
            Some(px.as_mut_ptr() as *mut _),
            &mut bi,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        let _ = DeleteObject(bmp.into());
        if righe != bh {
            return None;
        }
        if px.as_chunks::<4>().0.iter().all(|c| c[3] == 0) {
            px.as_chunks_mut::<4>()
                .0
                .iter_mut()
                .for_each(|c| c[3] = 255);
        }
        for c in px.as_chunks_mut::<4>().0 {
            for i in 0..3 {
                c[i] = c[i].min(c[3]);
            }
        }
        if (bw, bh) != (LATO, LATO) {
            let mut q = vec![0u8; (LATO * LATO * 4) as usize];
            let (ox, oy) = ((LATO - bw) / 2, (LATO - bh) / 2);
            for y in 0..bh {
                let da = (y * bw * 4) as usize;
                let a = (((y + oy) * LATO + ox) * 4) as usize;
                let n = (bw * 4) as usize;
                q[a..a + n].copy_from_slice(&px[da..da + n]);
            }
            px = q;
        }
        Some(Arc::new(px))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_processo_vale_il_suo_programma() {
        let k = vera(&format!("pid:{}", std::process::id())).into_owned();
        assert_eq!(
            k,
            format!("exe:{}", std::env::current_exe().unwrap().display())
        );
        assert_eq!(percorso(&k), k[4..]);
        assert_eq!(
            vera("pid:4294967295"),
            "",
            "chi non c'è più non ha un'icona"
        );
        assert_eq!(vera("MSEdge"), "MSEdge");
    }

    #[test]
    fn l_archivio_tiene_al_piu_256_icone() {
        let mut g: HashMap<String, Option<Icona>> =
            (1..QUANTE).map(|i| (format!("k{i}"), Some(None))).collect();
        sfoltisci(&mut g);
        assert_eq!(g.len(), QUANTE - 1, "not full yet");
        g.insert("on its way".into(), None);
        sfoltisci(&mut g);
        assert_eq!(g.keys().collect::<Vec<_>>(), ["on its way"]);
        println!("notch seen T133: at most 256 icons are kept, and those on their way stay");
    }

    #[test]
    fn the_shell_gives_programs_their_icon_and_pictures_a_thumbnail() {
        let picture =
            std::env::temp_dir().join(format!("beekeeper-notch-icon-{}.png", std::process::id()));
        let mut enc = png::Encoder::new(std::fs::File::create(&picture).unwrap(), 128, 64);
        enc.set_color(png::ColorType::Rgb);
        enc.write_header()
            .unwrap()
            .write_image_data(&[220, 20, 20].repeat(128 * 64))
            .unwrap();
        let exe = std::env::current_exe().unwrap();
        let keys = [
            format!("exe:{}", exe.display()),
            format!("file:{}", picture.display()),
        ];
        let mut got = [None, None];
        for (key, icon) in keys.iter().zip(&mut got) {
            // Asked for, then made on the worker thread (this program's may already be there for another test)
            let mut answer = chiedi(key);
            assert!(answer.is_none() || key.starts_with("exe:"), "{key}");
            for _ in 0..200 {
                if answer.is_some() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
                answer = chiedi(key);
            }
            *icon = answer.flatten();
        }
        let _ = std::fs::remove_file(&picture);
        for (key, icon) in keys.iter().zip(&got) {
            let icon = icon.as_ref().unwrap_or_else(|| panic!("no icon for {key}"));
            assert_eq!(icon.len(), (DIM * DIM * 4) as usize, "{key}");
        }
        // The picture itself, kept in shape: red in the middle, clear above it. Windows Server shows icons rather
        // than thumbnails by default, as the person's settings may
        let thumbnail = got[1].as_ref().unwrap();
        let at = |x: u32, y: u32| &thumbnail[((y * DIM + x) * 4) as usize..][..4];
        if at(32, 32)[2] > 180 && at(32, 32)[0] < 80 {
            assert_eq!(at(32, 4)[3], 0);
        }
        for icon in got.iter().flatten() {
            assert!(icon.as_chunks::<4>().0.iter().any(|p| p[3] > 200));
        }
        println!(
            "notch seen T133: programs' own shell icons, 64 px, made on a thread of their own"
        );
    }
}
