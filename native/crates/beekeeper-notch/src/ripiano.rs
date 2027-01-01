// Ported from LiquidNotch (https://github.com/heska99999-ai/LiquidNotch), MIT, Copyright (c) 2026 Heska99.
//! Ripiano dei file: si trascinano sul notch, restano lì e si riprendono da un'altra parte.
//! Here only the drag and drop, in and out; the app keeps the list.
use std::ffi::OsString;
use std::mem::ManuallyDrop;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{HWND, POINT, POINTL};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, DVASPECT_CONTENT, FORMATETC, IDataObject, IStream,
    STGMEDIUM, STREAM_SEEK_SET, TYMED_HGLOBAL, TYMED_ISTREAM,
};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE,
    IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop, ReleaseStgMedium,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_DataObject, CLSID_DragDropHelper, DragQueryFileW, FILEDESCRIPTORW, FILEGROUPDESCRIPTORW,
    HDROP, IDropTargetHelper, ILFree, SHCreateShellItemArrayFromIDLists, SHDoDragDrop,
    SHParseDisplayName,
};
use windows::core::{HSTRING, Ref, implement, w};

/// Più di così diventa un magazzino.
pub const MASSIMO: usize = 30;

/// Mentre si trascina fuori, il ripiano non deve riprendersi i suoi stessi file.
static USCITA: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Debug, PartialEq)]
pub struct Voce {
    pub id: u64,
    pub percorso: String,
    pub nome: String,
}

/// What a drag over the notch does; the points are physical screen pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum Trascina {
    Entra(i32, i32),
    Muove(i32, i32),
    Esce,
    /// Dropped here, with the files (at most `MASSIMO`).
    Lascia(i32, i32, Vec<PathBuf>),
    /// Dropped here, what is only inside the program dragged from (a picture of a browser, an attachment of mail): each
    /// one's name, as that program gives it, and its bytes.
    Dati(i32, i32, Vec<(String, Vec<u8>)>),
}

/// The most of all the dragged bytes that are taken.
const PESO_MASSIMO: usize = 256 * 1024 * 1024;

// ── Entrata ──────────────────────────────────────────────────────────────────

fn formato() -> FORMATETC {
    richiesta(CF_HDROP.0, -1, TYMED_HGLOBAL.0 as u32)
}

fn richiesta(tipo: u16, indice: i32, supporto: u32) -> FORMATETC {
    FORMATETC {
        cfFormat: tipo,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: indice,
        tymed: supporto,
    }
}

fn cf_descrittore() -> u16 {
    unsafe { RegisterClipboardFormatW(w!("FileGroupDescriptorW")) as u16 }
}

fn cf_contenuto() -> u16 {
    unsafe { RegisterClipboardFormatW(w!("FileContents")) as u16 }
}

fn ha_file(o: &IDataObject) -> bool {
    let virtuali = richiesta(cf_descrittore(), -1, TYMED_HGLOBAL.0 as u32);
    unsafe { o.QueryGetData(&formato()).is_ok() || o.QueryGetData(&virtuali).is_ok() }
}

/// The dragged things that are not files on disk: their names from the descriptor, then each one's bytes.
fn virtuali(o: &IDataObject) -> Vec<(String, Vec<u8>)> {
    let mut nomi: Vec<(String, Option<usize>)> = Vec::new();
    unsafe {
        let Ok(mut m) = o.GetData(&richiesta(cf_descrittore(), -1, TYMED_HGLOBAL.0 as u32)) else {
            return Vec::new();
        };
        let h = m.u.hGlobal;
        let p = GlobalLock(h) as *const FILEGROUPDESCRIPTORW;
        if !p.is_null() {
            let testa = std::mem::offset_of!(FILEGROUPDESCRIPTORW, fgd);
            let uno = std::mem::size_of::<FILEDESCRIPTORW>();
            let ci_stanno = GlobalSize(h).saturating_sub(testa) / uno;
            let n = (std::ptr::addr_of!((*p).cItems).read_unaligned() as usize)
                .min(ci_stanno)
                .min(MASSIMO);
            let primo = std::ptr::addr_of!((*p).fgd).cast::<FILEDESCRIPTORW>();
            for i in 0..n {
                let d = primo.add(i).read_unaligned();
                let nome = d.cFileName;
                let l = nome.iter().position(|c| *c == 0).unwrap_or(nome.len());
                let (alto, basso, flag) = (d.nFileSizeHigh, d.nFileSizeLow, d.dwFlags);
                // 0x40 = FD_FILESIZE
                let dim =
                    (flag & 0x40 != 0).then_some(((alto as u64) << 32 | basso as u64) as usize);
                nomi.push((String::from_utf16_lossy(&nome[..l]), dim));
            }
            let _ = GlobalUnlock(h);
        }
        ReleaseStgMedium(&mut m);
    }
    let mut resta = PESO_MASSIMO;
    let mut presi = Vec::new();
    for (i, (nome, dim)) in nomi.into_iter().enumerate() {
        let f = richiesta(
            cf_contenuto(),
            i as i32,
            (TYMED_ISTREAM.0 | TYMED_HGLOBAL.0) as u32,
        );
        let dati = unsafe {
            let Ok(mut m) = o.GetData(&f) else { continue };
            let dati = contenuto(&m, dim, resta);
            ReleaseStgMedium(&mut m);
            dati
        };
        if let Some(dati) = dati.filter(|d| !d.is_empty()) {
            resta -= dati.len();
            presi.push((nome, dati));
        }
    }
    presi
}

/// One dragged thing's bytes, if there are no more than `al_massimo`.
unsafe fn contenuto(m: &STGMEDIUM, dim: Option<usize>, al_massimo: usize) -> Option<Vec<u8>> {
    unsafe {
        if m.tymed == TYMED_ISTREAM.0 as u32 {
            let s: &ManuallyDrop<Option<IStream>> = &m.u.pstm;
            let s = s.as_ref()?;
            // Some programs leave the cursor at the end
            let _ = s.Seek(0, STREAM_SEEK_SET, None);
            return leggi_flusso(s, al_massimo);
        }
        if m.tymed != TYMED_HGLOBAL.0 as u32 {
            return None;
        }
        let h = m.u.hGlobal;
        // The memory is rounded up: the true size is in the descriptor
        let n = dim.unwrap_or(usize::MAX).min(GlobalSize(h));
        let p = GlobalLock(h) as *const u8;
        if p.is_null() {
            return None;
        }
        let v = (n <= al_massimo).then(|| std::slice::from_raw_parts(p, n).to_vec());
        let _ = GlobalUnlock(h);
        v
    }
}

fn leggi_flusso(s: &IStream, al_massimo: usize) -> Option<Vec<u8>> {
    let mut tutto = Vec::new();
    let mut b = vec![0u8; 1 << 18];
    loop {
        let mut letti = 0u32;
        let e = unsafe { s.Read(b.as_mut_ptr().cast(), b.len() as u32, Some(&mut letti)) };
        if e.is_err() || tutto.len() + letti as usize > al_massimo {
            return None;
        }
        if letti == 0 {
            return Some(tutto);
        }
        tutto.extend_from_slice(&b[..letti as usize]);
    }
}

fn percorsi(o: &IDataObject) -> Vec<PathBuf> {
    unsafe {
        let Ok(mut m) = o.GetData(&formato()) else {
            return Vec::new();
        };
        let h = HDROP(m.u.hGlobal.0);
        let n = DragQueryFileW(h, u32::MAX, None).min(MASSIMO as u32);
        let v: Vec<PathBuf> = (0..n)
            .map(|i| {
                let mut b = vec![0u16; DragQueryFileW(h, i, None) as usize + 1];
                let l = DragQueryFileW(h, i, Some(&mut b)) as usize;
                PathBuf::from(OsString::from_wide(&b[..l]))
            })
            .collect();
        ReleaseStgMedium(&mut m);
        v
    }
}

#[implement(IDropTarget)]
struct Bersaglio {
    hwnd: HWND,
    su: Box<dyn Fn(Trascina) -> bool>,
    aiuto: Option<IDropTargetHelper>,
    buono: AtomicBool,
}

/// Il ripiano prende sempre una copia o un riferimento: mai "sposta", che farebbe cancellare l'originale.
fn effetto(ammessi: DROPEFFECT, buono: bool) -> DROPEFFECT {
    match buono {
        true if ammessi.0 & DROPEFFECT_COPY.0 != 0 => DROPEFFECT_COPY,
        true if ammessi.0 & DROPEFFECT_LINK.0 != 0 => DROPEFFECT_LINK,
        _ => DROPEFFECT_NONE,
    }
}

impl IDropTarget_Impl for Bersaglio_Impl {
    fn DragEnter(
        &self,
        o: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        eff: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        // Files, and the notch takes them now (its shelf page is on): else the pointer says no drop here
        let buono = !USCITA.load(Ordering::Relaxed)
            && o.as_ref().is_some_and(ha_file)
            && (self.su)(Trascina::Entra(pt.x, pt.y));
        self.buono.store(buono, Ordering::Relaxed);
        unsafe {
            *eff = effetto(*eff, buono);
            if let Some(a) = &self.aiuto {
                let _ = a.DragEnter(self.hwnd, o.as_ref(), &POINT { x: pt.x, y: pt.y }, *eff);
            }
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        eff: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let buono = self.buono.load(Ordering::Relaxed);
        unsafe {
            *eff = effetto(*eff, buono);
            if let Some(a) = &self.aiuto {
                let _ = a.DragOver(&POINT { x: pt.x, y: pt.y }, *eff);
            }
        }
        if buono {
            (self.su)(Trascina::Muove(pt.x, pt.y));
        }
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        if let Some(a) = &self.aiuto {
            let _ = unsafe { a.DragLeave() };
        }
        if self.buono.swap(false, Ordering::Relaxed) {
            (self.su)(Trascina::Esce);
        }
        Ok(())
    }

    fn Drop(
        &self,
        o: Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        eff: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let buono = self.buono.swap(false, Ordering::Relaxed);
        unsafe {
            *eff = effetto(*eff, buono);
            if let Some(a) = &self.aiuto {
                let _ = a.Drop(o.as_ref(), &POINT { x: pt.x, y: pt.y }, *eff);
            }
        }
        if !buono {
            return Ok(());
        }
        let file = o.as_ref().map(percorsi).unwrap_or_default();
        let dati = match o.as_ref() {
            Some(o) if file.is_empty() => virtuali(o),
            _ => Vec::new(),
        };
        if !file.is_empty() {
            (self.su)(Trascina::Lascia(pt.x, pt.y, file));
        } else if !dati.is_empty() {
            (self.su)(Trascina::Dati(pt.x, pt.y, dati));
        } else {
            unsafe { *eff = DROPEFFECT_NONE };
            (self.su)(Trascina::Esce);
        }
        Ok(())
    }
}

/// Takes files dragged onto `hwnd` and tells `su`, also what is only inside the program dragged from (`Trascina::Dati`).
/// Call it on the window's thread, which it sets up for OLE.
pub fn registra(hwnd: HWND, su: impl Fn(Trascina) -> bool + 'static) {
    unsafe {
        if OleInitialize(None).is_err() {
            return;
        }
        let aiuto = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok();
        let b: IDropTarget = Bersaglio {
            hwnd,
            su: Box::new(su),
            aiuto,
            buono: AtomicBool::new(false),
        }
        .into();
        let _ = RegisterDragDrop(hwnd, &b);
    }
}

// ── Uscita ───────────────────────────────────────────────────────────────────

/// Lo stesso oggetto che userebbe Esplora file, così lo accettano tutti i programmi.
pub(crate) fn oggetto(percorsi: &[String]) -> Option<IDataObject> {
    unsafe {
        let mut liste: Vec<*const ITEMIDLIST> = Vec::new();
        for p in percorsi {
            let mut l = std::ptr::null_mut();
            if SHParseDisplayName(&HSTRING::from(p.as_str()), None, &mut l, 0, None).is_ok()
                && !l.is_null()
            {
                liste.push(l);
            }
        }
        let o = (!liste.is_empty())
            .then(|| {
                SHCreateShellItemArrayFromIDLists(&liste)
                    .and_then(|a| a.BindToHandler::<_, IDataObject>(None, &BHID_DataObject))
                    .ok()
            })
            .flatten();
        for l in liste {
            ILFree(Some(l));
        }
        o
    }
}

/// Trascina fuori e aspetta che si lasci il mouse. True when another program took the files. Call it without a
/// borrow on the window's state: the window keeps working meanwhile.
pub fn porta_fuori(hwnd: HWND, voci: &[Voce]) -> bool {
    let p: Vec<String> = voci.iter().map(|v| v.percorso.clone()).collect();
    let Some(o) = oggetto(&p) else { return false };
    USCITA.store(true, Ordering::Relaxed);
    let ammessi = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);
    let esito = unsafe { SHDoDragDrop(Some(hwnd), &o, None, ammessi) };
    USCITA.store(false, Ordering::Relaxed);
    esito.is_ok_and(|e| e != DROPEFFECT_NONE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cartella(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("notch-ripiano-{n}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn mai_sposta() {
        let tutti = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);
        assert_eq!(effetto(tutti, true), DROPEFFECT_COPY);
        assert_eq!(effetto(DROPEFFECT_MOVE, true), DROPEFFECT_NONE);
        assert_eq!(effetto(tutti, false), DROPEFFECT_NONE);
    }

    #[test]
    fn giro_completo_con_file_veri() {
        // Esce come da Esplora file e rientra: cartelle diverse, accenti e spazi compresi
        unsafe {
            let _ = OleInitialize(None);
        }
        let (a, b) = (cartella("a"), cartella("b"));
        let (f1, f2) = (a.join("perché no.txt"), b.join("due.txt"));
        std::fs::write(&f1, "uno").unwrap();
        std::fs::write(&f2, "due").unwrap();
        let p: Vec<String> = [&f1, &f2]
            .iter()
            .map(|f| f.to_string_lossy().into_owned())
            .collect();
        let o = oggetto(&p).expect("oggetto da trascinare");
        assert!(ha_file(&o));
        let mut letti: Vec<String> = percorsi(&o)
            .iter()
            .map(|p| std::fs::read_to_string(p).unwrap())
            .collect();
        letti.sort();
        assert_eq!(letti, ["due", "uno"]);
        assert!(oggetto(&["Z:\\non\\esiste.txt".into()]).is_none());
        std::fs::remove_dir_all(&a).unwrap();
        std::fs::remove_dir_all(&b).unwrap();
    }
}
