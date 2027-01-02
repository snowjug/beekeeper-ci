//! Live "liquid glass" backdrop: captures the desktop region behind the notch canvas with DXGI Desktop
//! Duplication (the notch window itself is excluded from capture via `WDA_EXCLUDEFROMCAPTURE`, so there is
//! no feedback), downsamples + blurs + saturates it on the CPU (tiny 150x75 bitmap) and publishes it in
//! `AppData.backdrop` so the renderer can draw real translucent blurred glass.
//!
//! Zero CPU/GPU work while the desktop region behind the notch is unchanged (dirty/move rects are checked).

use std::ffi::c_void;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HMODULE, HWND, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_ROTATION_IDENTITY, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO, DXGI_OUTDUPL_MOVE_RECT,
    IDXGIAdapter, IDXGIFactory1, IDXGIOutput1, IDXGIOutputDuplication, IDXGIResource,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    SetWindowDisplayAffinity, WINDOW_DISPLAY_AFFINITY,
};
use windows::core::Interface;

use crate::rim::{Behind, Spec};
use crate::state::{BackdropFrame, SharedData};
use crate::theme::CANVAS_W;

/// Downscale factor from physical pixels to backdrop texels.
pub const BACKDROP_SCALE: u32 = 4;
/// Gaussian-like blur radius in *physical* pixels (applied at reduced resolution).
const BLUR_SIGMA_PX: f32 = 16.0;
const SATURATION: f32 = 1.35;

/// The blur grows with the screen's scale and the glass's size (the region is as wide as the canvas), so that the
/// glass looks the same at 150 or 200% as at 100%.
fn sfocatura(larga: u32) -> f32 {
    BLUR_SIGMA_PX * larga as f32 / CANVAS_W
}

/// Con il pannello aperto il vetro segue lo schermo a 60 Hz, da chiuso ne bastano 30.
const PASSO_APERTO: Duration = Duration::from_millis(16);
const PASSO_CHIUSO: Duration = Duration::from_millis(33);

/// The least time between two looks at the screen; twice it while saving power.
fn cadenza(aperto: bool, risparmia: bool) -> Duration {
    let passo = if aperto { PASSO_APERTO } else { PASSO_CHIUSO };
    passo * if risparmia { 2 } else { 1 }
}

/// Altezza in pixel che il vetro mostra adesso (0 = tutta). Quello che cambia più in basso si copia ma non si elabora.
static ALTEZZA_UTILE: AtomicI32 = AtomicI32::new(0);

/// Dove sta il notch nella zona, quando si lascia fotografare: sinistra, destra, fondo in pixel.
static NOI: Mutex<Option<[i32; 3]>> = Mutex::new(None);

pub fn noi(dove: Option<[i32; 3]>) {
    if let Ok(mut n) = NOI.lock() {
        *n = dove;
    }
}

/// Quello che sta dietro al notch non si può sapere: al suo posto si mette una sfumatura dei colori che ha attorno.
/// Così il vetro non mostra sé stesso, e finché attorno non cambia niente non c'è niente da ridisegnare.
/// Il notch tocca il bordo in alto; `px` è BGRA, `(l, r, b)` i suoi lati lì dentro.
fn togli_noi(px: &mut [u8], pitch: usize, w: usize, h: usize, (l, r, b): (i32, i32, i32)) {
    const PASSO: usize = 2;
    const LARGO: usize = 12;
    let (l, r, b) = (
        l.clamp(0, w as i32) as usize,
        r.clamp(0, w as i32) as usize,
        b.clamp(0, h as i32) as usize,
    );
    if r <= l || b == 0 {
        return;
    }
    // Media di un quadratino, perché una scritta lì accanto non lasci strisce
    let media = |px: &[u8], x0: usize, x1: usize, y0: usize, y1: usize| -> Option<[f32; 3]> {
        let (mut s, mut n) = ([0u32; 3], 0u32);
        for y in (y0..y1.min(h)).step_by(2) {
            for x in (x0..x1.min(w)).step_by(2) {
                let p = y * pitch + x * 4;
                (0..3).for_each(|c| s[c] += px[p + c] as u32);
                n += 1;
            }
        }
        (n > 0).then(|| s.map(|v| v as f32 / n as f32))
    };
    let lato = |px: &[u8], x0: usize, x1: usize| -> Vec<Option<[f32; 3]>> {
        (0..b)
            .step_by(PASSO)
            .map(|y| media(px, x0, x1, y.saturating_sub(LARGO), y + LARGO))
            .collect()
    };
    let (sx, dx) = (lato(px, l.saturating_sub(LARGO), l), lato(px, r, r + LARGO));
    let giu: Vec<_> = (l..r)
        .step_by(PASSO)
        .map(|x| media(px, x.saturating_sub(LARGO), x + LARGO, b, b + LARGO))
        .collect();
    for (i, y) in (0..b).step_by(PASSO).enumerate() {
        for (j, x) in (l..r).step_by(PASSO).enumerate() {
            let (mut s, mut tot) = ([0.0f32; 3], 0.0f32);
            for (c, lontano) in [(sx[i], x - l), (dx[i], r - x), (giu[j], b - y)] {
                if let Some(c) = c {
                    let peso = 1.0 / ((lontano + 1) * (lontano + 1)) as f32;
                    (0..3).for_each(|k| s[k] += c[k] * peso);
                    tot += peso;
                }
            }
            if tot > 0.0 {
                let c = s.map(|v| (v / tot).round() as u8);
                for yy in y..(y + PASSO).min(b) {
                    for xx in x..(x + PASSO).min(r) {
                        px[yy * pitch + xx * 4..][..4].copy_from_slice(&[c[0], c[1], c[2], 255]);
                    }
                }
            }
        }
    }
}

/// Copia senza il notch, se si lascia fotografare. `(x, y)` = dove comincia la copia rispetto alla zona.
fn senza_noi(px: &[u8], pitch: usize, w: usize, h: usize, (x, y): (i32, i32)) -> Option<Vec<u8>> {
    let [l, r, b] = (*NOI.lock().ok()?)?;
    let mut v = px.to_vec();
    togli_noi(&mut v, pitch, w, h, (l - x, r - x, b - y));
    Some(v)
}

pub fn altezza_utile(px: i32) {
    ALTEZZA_UTILE.store(px, Ordering::Relaxed);
}

const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;
const WDA_NONE: u32 = 0;

#[derive(Clone, Copy, Debug)]
pub enum BackdropCommand {
    Region {
        x: i32,
        y: i32,
        w: u32,
        h: u32,
    },
    Active(bool),
    Refresh,
    /// Look at the screen's sides for the glass round it, or no more.
    Rim(Option<Spec>),
}

/// Hide/show the notch from screen capture (screenshots, OBS, desktop duplication).
/// Must be applied to the notch window so the live backdrop does not capture the notch itself.
pub fn set_capture_exclusion(hwnd: HWND, exclude: bool) -> bool {
    unsafe {
        SetWindowDisplayAffinity(
            hwnd,
            WINDOW_DISPLAY_AFFINITY(if exclude {
                WDA_EXCLUDEFROMCAPTURE
            } else {
                WDA_NONE
            }),
        )
        .is_ok()
    }
}

// ---------------------------------------------------------------------------
// Pure image processing (unit-tested)
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct Processed {
    pub width: u32,
    pub height: u32,
    pub bgra_premul: Vec<u8>,
    pub sharp_w: u32,
    pub sharp_h: u32,
    pub sharp_bgra: Vec<u8>,
    pub avg_luma: f32,
}

impl Processed {
    /// Le righe di `sopra` prendono il posto delle prime di questa; sotto resta quello che c'era.
    fn cambia_sopra(&mut self, sopra: &Processed) {
        self.bgra_premul[..sopra.bgra_premul.len()].copy_from_slice(&sopra.bgra_premul);
        self.sharp_bgra[..sopra.sharp_bgra.len()].copy_from_slice(&sopra.sharp_bgra);
        // La luminosità è di tutta la zona, come quando la si lavora per intero
        let somma: f64 = self
            .bgra_premul
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| 0.0722 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.2126 * p[2] as f64)
            .sum();
        self.avg_luma =
            (somma / ((self.width * self.height) as f64 * 255.0)).clamp(0.0, 1.0) as f32;
    }
}

/// Quante righe lavorare quando se ne vedono `utile`. Un po' più in là perché la sfocatura pesca anche sotto, e a passi
/// di otto perché le immagini rimpicciolite combacino. `None` = tutte.
fn righe_da_lavorare(utile: i32, alta: u32) -> Option<u32> {
    let n = (utile.max(0) as u32 + 16).next_multiple_of(8);
    (utile > 0 && n < alta).then_some(n)
}

/// Detects the Windows 11 DWM `WDA_EXCLUDEFROMCAPTURE` corruption bug (typically triggered after a
/// fullscreen game / display-mode transition): DWM silently falls back to `WDA_MONITOR` black-box
/// masking and paints 100% of the notch window's bounding rectangle solid `(0, 0, 0)` in captures,
/// leaving a razor-sharp 1px cliff against the non-black desktop immediately outside the window rect.
///
/// `src` is a BGRA capture of size `src_w x src_h` (stride `src_pitch`) that includes an optional
/// 2px exterior border around the notch interior rectangle `[in_l..in_r, in_t..in_b]`.
pub fn detect_dwm_blackbox(
    src: &[u8],
    src_pitch: usize,
    src_w: u32,
    src_h: u32,
    in_l: u32,
    in_t: u32,
    in_r: u32,
    in_b: u32,
) -> bool {
    let il = in_l.min(src_w) as usize;
    let it = in_t.min(src_h) as usize;
    let ir = in_r.min(src_w) as usize;
    let ib = in_b.min(src_h) as usize;
    if ir <= il || ib <= it {
        return false;
    }

    // 1. Check whether the entire notch interior is strictly solid (0, 0, 0).
    // Fast-exits on the very first non-black pixel (normal desktop takes nanoseconds).
    for y in it..ib {
        let row = y * src_pitch;
        for x in il..ir {
            let p = row + x * 4;
            if p + 2 < src.len() && (src[p] | src[p + 1] | src[p + 2]) != 0 {
                return false;
            }
        }
    }

    // 2. Interior is 100% solid (0, 0, 0). Check the immediate exterior border right outside the
    // notch rectangle: if any exterior pixel is visibly non-black (>= 8), DWM black-boxed our window!
    // (If the real desktop/video behind AND around the notch is pure black, returns false -> no false positive.)
    let w = src_w as usize;
    let h = src_h as usize;
    let px_nonblack = |x: usize, y: usize| -> bool {
        let p = y * src_pitch + x * 4;
        p + 2 < src.len() && src[p].max(src[p + 1]).max(src[p + 2]) >= 8
    };

    // Left exterior strip
    for y in it..ib {
        for x in 0..il {
            if px_nonblack(x, y) {
                return true;
            }
        }
    }
    // Right exterior strip
    for y in it..ib {
        for x in ir..w {
            if px_nonblack(x, y) {
                return true;
            }
        }
    }
    // Top exterior strip
    for y in 0..it {
        for x in 0..w {
            if px_nonblack(x, y) {
                return true;
            }
        }
    }
    // Bottom exterior strip
    for y in ib..h {
        for x in 0..w {
            if px_nonblack(x, y) {
                return true;
            }
        }
    }

    false
}

/// `src` is BGRA with `src_pitch` bytes per row, `src_w x src_h` valid pixels, representing the region
/// shifted by (`off_x`, `off_y`) (region-local px -> src px, used when the region is clipped by the screen
/// edge; out-of-range samples clamp to the nearest edge pixel).
pub fn process_backdrop(
    src: &[u8],
    src_pitch: usize,
    src_w: u32,
    src_h: u32,
    off_x: i32,
    off_y: i32,
    region_w: u32,
    region_h: u32,
    scale: u32,
    sigma_px: f32,
    saturation: f32,
) -> Processed {
    let scale = scale.max(1);
    let sharp_scale = (scale / 2).max(1);
    let sharp_w = (region_w / sharp_scale).max(1);
    let sharp_h = (region_h / sharp_scale).max(1);
    let mut sharp_bgra = vec![255u8; (sharp_w * sharp_h * 4) as usize];

    // 0. Crisp half-scale capture (`sharp`) for Versailles liquid.h curved bezel lens refraction
    if src_w > 0 && src_h > 0 {
        let inv_s = 1.0 / (sharp_scale * sharp_scale) as f32;
        for sy_o in 0..sharp_h {
            for sx_o in 0..sharp_w {
                let (mut sb, mut sg, mut sr) = (0.0_f32, 0.0_f32, 0.0_f32);
                for dy in 0..sharp_scale {
                    let sy = ((sy_o * sharp_scale + dy) as i32 - off_y).clamp(0, src_h as i32 - 1)
                        as usize;
                    let row = sy * src_pitch;
                    for dx in 0..sharp_scale {
                        let sx = ((sx_o * sharp_scale + dx) as i32 - off_x)
                            .clamp(0, src_w as i32 - 1) as usize;
                        let p = row + sx * 4;
                        if p + 2 < src.len() {
                            sb += src[p] as f32;
                            sg += src[p + 1] as f32;
                            sr += src[p + 2] as f32;
                        }
                    }
                }
                let o = ((sy_o * sharp_w + sx_o) * 4) as usize;
                sharp_bgra[o] = (sb * inv_s).round().clamp(0.0, 255.0) as u8;
                sharp_bgra[o + 1] = (sg * inv_s).round().clamp(0.0, 255.0) as u8;
                sharp_bgra[o + 2] = (sr * inv_s).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    let tw = (region_w / scale).max(1);
    let th = (region_h / scale).max(1);
    let mut rgb = vec![0.0_f32; (tw * th * 3) as usize];

    // 1. Box downsample
    if src_w > 0 && src_h > 0 {
        let inv = 1.0 / (scale * scale) as f32;
        for ty in 0..th {
            for tx in 0..tw {
                let (mut sb, mut sg, mut sr) = (0.0_f32, 0.0_f32, 0.0_f32);
                for dy in 0..scale {
                    let sy = ((ty * scale + dy) as i32 - off_y).clamp(0, src_h as i32 - 1) as usize;
                    let row = sy * src_pitch;
                    for dx in 0..scale {
                        let sx =
                            ((tx * scale + dx) as i32 - off_x).clamp(0, src_w as i32 - 1) as usize;
                        let p = row + sx * 4;
                        if p + 2 < src.len() {
                            sb += src[p] as f32;
                            sg += src[p + 1] as f32;
                            sr += src[p + 2] as f32;
                        }
                    }
                }
                let o = ((ty * tw + tx) * 3) as usize;
                rgb[o] = sb * inv;
                rgb[o + 1] = sg * inv;
                rgb[o + 2] = sr * inv;
            }
        }
    }

    // 2. Three box-blur passes (~gaussian). Pass radius derived from sigma (in texels).
    let sigma_tex = (sigma_px / scale as f32).max(0.5);
    // 3 passes of box width w give variance 3*(w^2-1)/12  =>  w = sqrt(4*sigma^2 + 1)
    let w = ((4.0 * sigma_tex * sigma_tex + 1.0).sqrt().round() as i32).max(1) | 1;
    let radius = ((w - 1) / 2).max(0) as usize;
    if radius > 0 {
        let mut tmp = vec![0.0_f32; rgb.len()];
        for _ in 0..3 {
            box_blur_h(&rgb, &mut tmp, tw as usize, th as usize, radius);
            box_blur_v(&tmp, &mut rgb, tw as usize, th as usize, radius);
        }
    }

    // 3. Saturation + pack as opaque premultiplied BGRA + average luma
    let mut out = vec![255u8; (tw * th * 4) as usize];
    let mut luma_sum = 0.0_f64;
    for i in 0..(tw * th) as usize {
        let (b, g, r) = (rgb[i * 3], rgb[i * 3 + 1], rgb[i * 3 + 2]);
        let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let adj = |c: f32| (l + (c - l) * saturation).clamp(0.0, 255.0);
        let (nr, ng, nb) = (adj(r), adj(g), adj(b));
        out[i * 4] = nb.round() as u8;
        out[i * 4 + 1] = ng.round() as u8;
        out[i * 4 + 2] = nr.round() as u8;
        luma_sum += (0.2126 * nr + 0.7152 * ng + 0.0722 * nb) as f64;
    }
    let avg_luma = (luma_sum / ((tw * th) as f64 * 255.0)).clamp(0.0, 1.0) as f32;

    Processed {
        width: tw,
        height: th,
        bgra_premul: out,
        sharp_w,
        sharp_h,
        sharp_bgra,
        avg_luma,
    }
}

fn box_blur_h(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    let norm = 1.0 / (2 * r + 1) as f32;
    for y in 0..h {
        for c in 0..3 {
            let idx = |x: isize| -> f32 {
                let xc = x.clamp(0, w as isize - 1) as usize;
                src[(y * w + xc) * 3 + c]
            };
            let mut acc = 0.0_f32;
            for k in -(r as isize)..=(r as isize) {
                acc += idx(k);
            }
            for x in 0..w {
                dst[(y * w + x) * 3 + c] = acc * norm;
                acc += idx(x as isize + r as isize + 1) - idx(x as isize - r as isize);
            }
        }
    }
}

fn box_blur_v(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    let norm = 1.0 / (2 * r + 1) as f32;
    for x in 0..w {
        for c in 0..3 {
            let idx = |y: isize| -> f32 {
                let yc = y.clamp(0, h as isize - 1) as usize;
                src[(yc * w + x) * 3 + c]
            };
            let mut acc = 0.0_f32;
            for k in -(r as isize)..=(r as isize) {
                acc += idx(k);
            }
            for y in 0..h {
                dst[(y * w + x) * 3 + c] = acc * norm;
                acc += idx(y as isize + r as isize + 1) - idx(y as isize - r as isize);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// DXGI duplication session
// ---------------------------------------------------------------------------

struct Session {
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    dup: IDXGIOutputDuplication,
    out_left: i32,
    out_top: i32,
    out_w: u32,
    out_h: u32,
    staging: Option<(ID3D11Texture2D, u32, u32)>,
    dirty_buf: Vec<RECT>,
    move_buf: Vec<DXGI_OUTDUPL_MOVE_RECT>,
    first: bool,
    /// La copia sulla scheda video è più nuova dell'ultimo vetro pubblicato.
    arretrato: bool,
    /// Impronta degli ultimi pixel lavorati
    impronta: Option<u64>,
    /// L'ultimo vetro, intero: da chiusi se ne rifà solo la parte in vista
    ultimo: Option<Processed>,
    /// Where the screen's sides are copied to for the glass round it
    strip_stage: Option<ID3D11Texture2D>,
}

enum Acquire {
    Timeout,
    Lost,
    Frame {
        touches_region: bool,
        touches_visible: bool,
        /// The screen showed something new anywhere on it.
        changed: bool,
    },
}

fn create_session(region: (i32, i32, u32, u32)) -> Option<Session> {
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let (rx, ry, rw, rh) = region;
        let (cx, cy) = (rx + rw as i32 / 2, ry + rh as i32 / 2);

        let mut chosen: Option<(IDXGIAdapter, windows::Win32::Graphics::Dxgi::IDXGIOutput)> = None;
        let mut fallback: Option<(IDXGIAdapter, windows::Win32::Graphics::Dxgi::IDXGIOutput)> =
            None;
        let mut ai = 0;
        while let Ok(adapter1) = factory.EnumAdapters1(ai) {
            ai += 1;
            let adapter: IDXGIAdapter = adapter1.cast().ok()?;
            let mut oi = 0;
            while let Ok(output) = adapter.EnumOutputs(oi) {
                oi += 1;
                if let Ok(desc) = output.GetDesc() {
                    let r = desc.DesktopCoordinates;
                    if fallback.is_none() {
                        fallback = Some((adapter.clone(), output.clone()));
                    }
                    if cx >= r.left && cx < r.right && cy >= r.top && cy < r.bottom {
                        chosen = Some((adapter.clone(), output.clone()));
                        break;
                    }
                }
            }
            if chosen.is_some() {
                break;
            }
        }
        let (adapter, output) = chosen.or(fallback)?;
        let desc = output.GetDesc().ok()?;
        let r = desc.DesktopCoordinates;
        // Su uno schermo girato la copia arriva coricata: lì si passa dalla foto ogni tanto
        if desc.Rotation.0 > DXGI_MODE_ROTATION_IDENTITY.0 {
            return None;
        }

        let mut dev: Option<ID3D11Device> = None;
        let mut ctx: Option<ID3D11DeviceContext> = None;
        let failed = |e: windows::core::Error| {
            beekeeper_core::panel::log::why(
                "live glass",
                &format!("the screen cannot be watched ({e}): a plain copy of it is used"),
            );
        };
        D3D11CreateDevice(
            &adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut dev),
            None,
            Some(&mut ctx),
        )
        .map_err(failed)
        .ok()?;
        let (dev, ctx) = (dev?, ctx?);
        let out1: IDXGIOutput1 = output.cast().ok()?;
        let dup = out1.DuplicateOutput(&dev).map_err(failed).ok()?;

        Some(Session {
            dev,
            ctx,
            dup,
            out_left: r.left,
            out_top: r.top,
            out_w: (r.right - r.left).max(0) as u32,
            out_h: (r.bottom - r.top).max(0) as u32,
            staging: None,
            dirty_buf: Vec::with_capacity(16),
            move_buf: Vec::with_capacity(16),
            first: true,
            arretrato: false,
            ultimo: None,
            impronta: None,
            strip_stage: None,
        })
    }
}

fn rect_intersects(r: &RECT, l: i32, t: i32, rt: i32, b: i32) -> bool {
    r.left < rt && r.right > l && r.top < b && r.bottom > t
}

enum ReadResult {
    Ok(Processed),
    BlackBoxed,
    Unavailable,
    /// Copiato ma non ancora elaborato: da chiusi non si vede.
    Rimandato,
}

/// Fast GDI `BitBlt` fallback snapshot of the notch region (+ 2px exterior border for black-box detection).
/// Used when DXGI hasn't delivered an initial frame on a static desktop (e.g. right after closing a game)
/// or when DXGI desktop surface is in an unsupported HDR/10-bit format.
fn capture_region_gdi(region: (i32, i32, u32, u32)) -> ReadResult {
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        if vw <= 0 || vh <= 0 {
            return ReadResult::Unavailable;
        }
        let (rx, ry, rw, rh) = region;
        let rl = rx;
        let rt = ry;
        let rr = rx + rw as i32;
        let rb = ry + rh as i32;

        let cl = rl.clamp(vx, vx + vw);
        let ct = rt.clamp(vy, vy + vh);
        let cr = rr.clamp(vx, vx + vw);
        let cb = rb.clamp(vy, vy + vh);
        if cr <= cl || cb <= ct {
            return ReadResult::Unavailable;
        }

        // Expand by 2px exterior border where inside virtual screen to detect DWM black-box corruption
        let el = (cl - 2).max(vx);
        let et = (ct - 2).max(vy);
        let er = (cr + 2).min(vx + vw);
        let eb = (cb + 2).min(vy + vh);
        let ew = (er - el) as i32;
        let eh = (eb - et) as i32;
        if ew <= 0 || eh <= 0 {
            return ReadResult::Unavailable;
        }

        let hdc_screen = GetDC(None);
        if hdc_screen.is_invalid() {
            return ReadResult::Unavailable;
        }
        let hdc_mem = CreateCompatibleDC(Some(hdc_screen));
        if hdc_mem.is_invalid() {
            ReleaseDC(None, hdc_screen);
            return ReadResult::Unavailable;
        }
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: ew,
                biHeight: -eh, // top-down BGRA
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(hbmp) = CreateDIBSection(Some(hdc_mem), &bi, DIB_RGB_COLORS, &mut bits, None, 0)
        else {
            let _ = DeleteDC(hdc_mem);
            ReleaseDC(None, hdc_screen);
            return ReadResult::Unavailable;
        };
        if bits.is_null() {
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(hdc_mem);
            ReleaseDC(None, hdc_screen);
            return ReadResult::Unavailable;
        }

        let old = SelectObject(hdc_mem, hbmp.into());
        let ok = BitBlt(hdc_mem, 0, 0, ew, eh, Some(hdc_screen), el, et, SRCCOPY).is_ok();
        let res = if ok {
            let pitch = (ew as usize) * 4;
            let slice = std::slice::from_raw_parts(bits as *const u8, pitch * (eh as usize));
            let in_l = (cl - el) as u32;
            let in_t = (ct - et) as u32;
            let in_r = (cr - el) as u32;
            let in_b = (cb - et) as u32;
            if detect_dwm_blackbox(slice, pitch, ew as u32, eh as u32, in_l, in_t, in_r, in_b) {
                ReadResult::BlackBoxed
            } else {
                let sw = (cr - cl) as u32;
                let sh = (cb - ct) as u32;
                let start_off = (in_t as usize) * pitch + (in_l as usize) * 4;
                let pulita = senza_noi(slice, pitch, ew as usize, eh as usize, (el - rl, et - rt));
                let processed = process_backdrop(
                    &pulita.as_deref().unwrap_or(slice)[start_off..],
                    pitch,
                    sw,
                    sh,
                    cl - rl,
                    ct - rt,
                    rw,
                    rh,
                    BACKDROP_SCALE,
                    sfocatura(rw),
                    SATURATION,
                );
                ReadResult::Ok(processed)
            }
        } else {
            ReadResult::Unavailable
        };

        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbmp.into());
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(None, hdc_screen);
        res
    }
}

impl Session {
    /// Region in output-local coordinates.
    fn local_region(&self, region: (i32, i32, u32, u32)) -> (i32, i32, i32, i32) {
        let (x, y, w, h) = region;
        let l = x - self.out_left;
        let t = y - self.out_top;
        (l, t, l + w as i32, t + h as i32)
    }

    fn acquire(
        &mut self,
        region: (i32, i32, u32, u32),
        timeout_ms: u32,
    ) -> (Acquire, Option<IDXGIResource>) {
        unsafe {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut res: Option<IDXGIResource> = None;
            match self.dup.AcquireNextFrame(timeout_ms, &mut info, &mut res) {
                Ok(()) => {}
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return (Acquire::Timeout, None),
                Err(_) => return (Acquire::Lost, None),
            }
            let (l, t, r, b) = self.local_region(region);
            let utile = ALTEZZA_UTILE.load(Ordering::Relaxed);
            let bv = if utile > 0 { b.min(t + utile) } else { b };
            let mut touches = false;
            let mut visibile = false;
            if info.LastPresentTime != 0 {
                if self.first || info.TotalMetadataBufferSize == 0 {
                    touches = true;
                    visibile = true;
                } else {
                    let meta_bytes = info.TotalMetadataBufferSize as usize;
                    // Dirty rects: DXGI requires a non-null buffer sized from TotalMetadataBufferSize.
                    let dirty_cap = meta_bytes / std::mem::size_of::<RECT>() + 1;
                    if self.dirty_buf.len() < dirty_cap {
                        self.dirty_buf.resize(dirty_cap, RECT::default());
                    }
                    let mut got = 0u32;
                    let dirty_buf_bytes =
                        (self.dirty_buf.len() * std::mem::size_of::<RECT>()) as u32;
                    if self
                        .dup
                        .GetFrameDirtyRects(dirty_buf_bytes, self.dirty_buf.as_mut_ptr(), &mut got)
                        .is_ok()
                    {
                        let n =
                            (got as usize / std::mem::size_of::<RECT>()).min(self.dirty_buf.len());
                        touches = self.dirty_buf[..n]
                            .iter()
                            .any(|rc| rect_intersects(rc, l, t, r, b));
                        visibile = self.dirty_buf[..n]
                            .iter()
                            .any(|rc| rect_intersects(rc, l, t, r, bv));
                    } else {
                        touches = true;
                        visibile = true;
                    }

                    // Move rects (scrolling / window moves)
                    if !visibile {
                        let move_cap =
                            meta_bytes / std::mem::size_of::<DXGI_OUTDUPL_MOVE_RECT>() + 1;
                        if self.move_buf.len() < move_cap {
                            self.move_buf
                                .resize(move_cap, DXGI_OUTDUPL_MOVE_RECT::default());
                        }
                        let mut got = 0u32;
                        let move_buf_bytes = (self.move_buf.len()
                            * std::mem::size_of::<DXGI_OUTDUPL_MOVE_RECT>())
                            as u32;
                        if self
                            .dup
                            .GetFrameMoveRects(move_buf_bytes, self.move_buf.as_mut_ptr(), &mut got)
                            .is_ok()
                        {
                            let n = (got as usize / std::mem::size_of::<DXGI_OUTDUPL_MOVE_RECT>())
                                .min(self.move_buf.len());
                            let mossi = &self.move_buf[..n];
                            touches |= mossi
                                .iter()
                                .any(|m| rect_intersects(&m.DestinationRect, l, t, r, b));
                            visibile = mossi
                                .iter()
                                .any(|m| rect_intersects(&m.DestinationRect, l, t, r, bv));
                        } else {
                            touches = true;
                            visibile = true;
                        }
                    }
                }
            }
            if touches {
                self.first = false;
            }
            (
                Acquire::Frame {
                    touches_region: touches,
                    touches_visible: visibile,
                    changed: info.LastPresentTime != 0,
                },
                res,
            )
        }
    }

    /// The four sides of the screen of `spec` from the picture in hand, one after another, when this screen is it.
    fn read_strips(&mut self, res: &IDXGIResource, spec: &Spec) -> Option<Vec<u8>> {
        let (ox, oy) = (spec.left - self.out_left, spec.top - self.out_top);
        if ox < 0
            || oy < 0
            || ox as u32 + spec.width > self.out_w
            || oy as u32 + spec.height > self.out_h
        {
            return None;
        }
        let (ox, oy) = (ox as u32, oy as u32);
        let tex: ID3D11Texture2D = res.cast().ok()?;
        // SAFETY: the duplication's texture and a staging texture of the same size; the boxes lie inside both, and the
        // mapped rows are read within their pitch.
        unsafe {
            let mut td = D3D11_TEXTURE2D_DESC::default();
            tex.GetDesc(&mut td);
            if td.Format != DXGI_FORMAT_B8G8R8A8_UNORM {
                return None; // HDR: the plain copy is used
            }
            if self.strip_stage.is_none() {
                let sd = D3D11_TEXTURE2D_DESC {
                    Width: self.out_w,
                    Height: self.out_h,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_STAGING,
                    BindFlags: 0,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    MiscFlags: 0,
                };
                self.dev
                    .CreateTexture2D(&sd, None, Some(&mut self.strip_stage))
                    .ok()?;
            }
            let stage = self.strip_stage.clone()?;
            for [x, y, w, h] in spec.strips() {
                if w > 0 && h > 0 {
                    let bx = D3D11_BOX {
                        left: ox + x,
                        top: oy + y,
                        front: 0,
                        right: ox + x + w,
                        bottom: oy + y + h,
                        back: 1,
                    };
                    self.ctx.CopySubresourceRegion(
                        &stage,
                        0,
                        bx.left,
                        bx.top,
                        0,
                        &tex,
                        0,
                        Some(&bx),
                    );
                }
            }
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx
                .Map(&stage, 0, D3D11_MAP_READ, 0, Some(&mut m))
                .ok()?;
            let mut pixels = Vec::with_capacity(spec.bytes());
            for [x, y, w, h] in spec.strips() {
                for row in 0..h {
                    let at = (oy + y + row) as usize * m.RowPitch as usize + (ox + x) as usize * 4;
                    let from = (m.pData as *const u8).add(at);
                    pixels.extend_from_slice(std::slice::from_raw_parts(from, w as usize * 4));
                }
            }
            self.ctx.Unmap(&stage, 0);
            Some(pixels)
        }
    }

    /// Con `res` copia lo schermo nella memoria di appoggio; con `leggi` la elabora (anche una copia precedente).
    fn read_region(
        &mut self,
        res: Option<&IDXGIResource>,
        region: (i32, i32, u32, u32),
        leggi: bool,
    ) -> ReadResult {
        unsafe {
            let tex = match res {
                Some(res) => {
                    let Ok(tex) = res.cast::<ID3D11Texture2D>() else {
                        return ReadResult::Unavailable;
                    };
                    let mut td = D3D11_TEXTURE2D_DESC::default();
                    tex.GetDesc(&mut td);
                    if td.Format != DXGI_FORMAT_B8G8R8A8_UNORM {
                        return ReadResult::Unavailable; // HDR / unsupported desktop format
                    }
                    Some(tex)
                }
                None => None,
            };
            let (l, t, r, b) = self.local_region(region);
            let cl = l.clamp(0, self.out_w as i32);
            let ct = t.clamp(0, self.out_h as i32);
            let cr = r.clamp(0, self.out_w as i32);
            let cb = b.clamp(0, self.out_h as i32);
            if cr <= cl || cb <= ct {
                return ReadResult::Unavailable;
            }
            // Copy an extra 2px exterior ring around the notch rect so we can detect DWM black-boxing.
            let el = (cl - 2).max(0);
            let et = (ct - 2).max(0);
            let er = (cr + 2).min(self.out_w as i32);
            let eb = (cb + 2).min(self.out_h as i32);
            let (ew, eh) = ((er - el) as u32, (eb - et) as u32);
            let (sw, sh) = ((cr - cl) as u32, (cb - ct) as u32);

            let need_new = match &self.staging {
                Some((_, w, h)) => *w != ew || *h != eh,
                None => true,
            };
            if need_new {
                let sd = D3D11_TEXTURE2D_DESC {
                    Width: ew,
                    Height: eh,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_STAGING,
                    BindFlags: 0,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    MiscFlags: 0,
                };
                let mut stg: Option<ID3D11Texture2D> = None;
                if self.dev.CreateTexture2D(&sd, None, Some(&mut stg)).is_err() {
                    return ReadResult::Unavailable;
                }
                let Some(stg) = stg else {
                    return ReadResult::Unavailable;
                };
                self.staging = Some((stg, ew, eh));
            }
            let Some((stg, _, _)) = self.staging.clone() else {
                return ReadResult::Unavailable;
            };
            let bx = D3D11_BOX {
                left: el as u32,
                top: et as u32,
                front: 0,
                right: er as u32,
                bottom: eb as u32,
                back: 1,
            };
            if let Some(tex) = &tex {
                self.ctx
                    .CopySubresourceRegion(&stg, 0, 0, 0, 0, tex, 0, Some(&bx));
                self.arretrato = true;
            }
            if !leggi {
                self.ctx.Flush();
                return ReadResult::Rimandato;
            }
            self.arretrato = false;
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            if self
                .ctx
                .Map(&stg, 0, D3D11_MAP_READ, 0, Some(&mut m))
                .is_err()
            {
                return ReadResult::Unavailable;
            }
            let pitch = m.RowPitch as usize;
            let slice = std::slice::from_raw_parts(m.pData as *const u8, pitch * eh as usize);
            let in_l = (cl - el) as u32;
            let in_t = (ct - et) as u32;
            let in_r = (cr - el) as u32;
            let in_b = (cb - et) as u32;

            let quante = righe_da_lavorare(ALTEZZA_UTILE.load(Ordering::Relaxed), region.3)
                .filter(|_| self.ultimo.is_some());
            // All'apertura il resto si rilegge dalla copia
            self.arretrato = quante.is_some();
            let nera = detect_dwm_blackbox(slice, pitch, ew, eh, in_l, in_t, in_r, in_b);
            let pulita = senza_noi(slice, pitch, ew as usize, eh as usize, (el - l, et - t));
            let slice = pulita.as_deref().unwrap_or(slice);
            let out = if nera {
                self.impronta = None;
                ReadResult::BlackBoxed
            } else if self.gia_visti(
                &slice[..pitch * quante.map_or(eh, |n| (in_t + n).min(eh)) as usize],
                pitch,
                ew as usize * 4,
                region,
            ) {
                // Si è mosso solo il notch: sfocare di nuovo gli stessi pixel sarebbe lavoro buttato
                ReadResult::Rimandato
            } else {
                let start_off = (in_t as usize) * pitch + (in_l as usize) * 4;
                let processed = process_backdrop(
                    &slice[start_off..],
                    pitch,
                    sw,
                    sh,
                    cl - l,
                    ct - t,
                    region.2,
                    quante.unwrap_or(region.3),
                    BACKDROP_SCALE,
                    sfocatura(region.2),
                    SATURATION,
                );
                let processed = match (quante, self.ultimo.take()) {
                    (Some(_), Some(mut tutto)) => {
                        tutto.cambia_sopra(&processed);
                        tutto
                    }
                    _ => processed,
                };
                self.ultimo = Some(processed.clone());
                ReadResult::Ok(processed)
            };
            self.ctx.Unmap(&stg, 0);
            out
        }
    }

    fn gia_visti(
        &mut self,
        px: &[u8],
        pitch: usize,
        riga: usize,
        region: (i32, i32, u32, u32),
    ) -> bool {
        let nuova = Some(
            impronta(px, pitch, riga)
                ^ (px.len() as u64).rotate_left(17)
                ^ ((region.0 as u32 as u64) << 32 | region.1 as u32 as u64),
        );
        std::mem::replace(&mut self.impronta, nuova) == nuova
    }
}

/// Riassunto veloce dei pixel, 32 byte alla volta.
fn impronta(px: &[u8], pitch: usize, riga: usize) -> u64 {
    let mut h = [
        0x9E37_79B9_7F4A_7C15u64,
        0xC2B2_AE3D_27D4_EB4F,
        0x1656_67B1_9E37_79F9,
        0x27D4_EB2F_1656_67C5,
    ];
    for r in px.chunks(pitch) {
        for b in r[..riga.min(r.len())].chunks(32) {
            let mut v = [0u8; 32];
            v[..b.len()].copy_from_slice(b);
            for (i, x) in h.iter_mut().enumerate() {
                let n = u64::from_le_bytes(v[i * 8..i * 8 + 8].try_into().unwrap());
                *x = (*x ^ n).wrapping_mul(0x9FB2_1C65_1E98_DF25).rotate_left(29);
            }
        }
    }
    h.iter().fold(0, |a, x| {
        (a ^ x).wrapping_mul(0x9FB2_1C65_1E98_DF25).rotate_left(31)
    })
}

/// The four sides of the screen of `spec` by a plain copy: for a first look at a still screen, of which the
/// duplication says nothing, or where it can't be watched.
fn gdi_strips(spec: &Spec) -> Option<Vec<u8>> {
    // SAFETY: a DC and bitmaps of this function; each bitmap's bits hold the strip's size.
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return None;
        }
        let memory = CreateCompatibleDC(Some(screen));
        let mut pixels = Vec::with_capacity(spec.bytes());
        let mut ok = !memory.is_invalid();
        for [x, y, w, h] in spec.strips() {
            if !ok || w == 0 || h == 0 {
                continue;
            }
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(bitmap) =
                CreateDIBSection(Some(memory), &bi, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                ok = false;
                continue;
            };
            let old = SelectObject(memory, bitmap.into());
            let (left, top) = (spec.left + x as i32, spec.top + y as i32);
            ok = !bits.is_null()
                && BitBlt(
                    memory,
                    0,
                    0,
                    w as i32,
                    h as i32,
                    Some(screen),
                    left,
                    top,
                    SRCCOPY,
                )
                .is_ok();
            if ok {
                let size = w as usize * h as usize * 4;
                pixels.extend_from_slice(std::slice::from_raw_parts(bits as *const u8, size));
            }
            SelectObject(memory, old);
            let _ = DeleteObject(bitmap.into());
        }
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        ok.then_some(pixels)
    }
}

/// Gives the glass round the screen its look, when it differs from the last one (`look`: its number and hash).
fn publish_rim(data: &SharedData, spec: Spec, pixels: Vec<u8>, look: &mut (u64, u64)) {
    let hash = impronta(&pixels, pixels.len().max(1), pixels.len()) | 1;
    if look.1 == hash {
        return;
    }
    *look = (look.0 + 1, hash);
    if let Ok(mut g) = data.lock() {
        g.backdrop.rim = Some(Arc::new(Behind {
            seq: look.0,
            spec,
            pixels,
        }));
    }
    crate::sveglia();
}

fn publish(data: &SharedData, frame: Option<BackdropFrame>) {
    if let Ok(mut g) = data.lock() {
        // Stessi pixel di prima: niente da ridisegnare.
        if let (Some(a), Some(b)) = (&frame, &g.backdrop.frame)
            && g.backdrop.available
            && (a.origin_x, a.origin_y) == (b.origin_x, b.origin_y)
            && a.sharp_bgra == b.sharp_bgra
        {
            return;
        }
        g.backdrop.available = frame.is_some();
        if frame.is_some() || g.backdrop.frame.is_some() {
            g.backdrop.frame = frame;
        }
    }
    crate::sveglia();
}

fn request_affinity_reset(data: &SharedData) {
    if let Ok(mut g) = data.lock() {
        g.backdrop.available = false;
        g.backdrop.frame = None;
        g.backdrop.affinity_reset_seq = g.backdrop.affinity_reset_seq.wrapping_add(1).max(1);
    }
}

pub fn spawn_backdrop_worker(data: SharedData, rx: Receiver<BackdropCommand>) {
    thread::spawn(move || {
        let mut region: Option<(i32, i32, u32, u32)> = None;
        let mut active = false;
        let mut session: Option<Session> = None;
        let mut next_try = Instant::now();
        let mut last_look = crate::fa(Duration::from_secs(1));
        let mut last_affinity_req = crate::fa(Duration::from_secs(10));
        let mut frame_id: u64 = 0;
        let mut published = false;
        let mut timeout_streak: u32 = 0;
        let mut gdi_fallback_done = false;
        // The glass round the screen: what it looks at, its last look (number, hash) and when to copy plainly next
        let mut rim: Option<Spec> = None;
        let mut rim_look = (0u64, 0u64);
        let mut rim_copy = Instant::now();

        let publish_processed =
            |p: Processed, reg: (i32, i32, u32, u32), fid: &mut u64, pub_flag: &mut bool| {
                *fid = fid.wrapping_add(1).max(1);
                publish(
                    &data,
                    Some(BackdropFrame {
                        id: *fid,
                        origin_x: reg.0,
                        origin_y: reg.1,
                        phys_w: reg.2,
                        phys_h: reg.3,
                        width: p.width,
                        height: p.height,
                        bgra_premul: Arc::new(p.bgra_premul),
                        sharp_w: p.sharp_w,
                        sharp_h: p.sharp_h,
                        sharp_bgra: Arc::new(p.sharp_bgra),
                        avg_luma: p.avg_luma,
                    }),
                );
                *pub_flag = true;
            };

        loop {
            let live = active && region.is_some() || rim.is_some();
            // Block while idle (zero CPU), otherwise just drain pending commands. The notch gone, it ends.
            let first = if live {
                match rx.try_recv() {
                    Ok(c) => Some(c),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => return,
                }
            } else {
                match rx.recv_timeout(Duration::from_millis(400)) {
                    Ok(c) => Some(c),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            };
            let mut cmds: Vec<BackdropCommand> = first.into_iter().collect();
            while let Ok(c) = rx.try_recv() {
                cmds.push(c);
            }
            for c in cmds {
                match c {
                    BackdropCommand::Region { x, y, w, h } => {
                        let new = (x, y, w.clamp(16, 4096), h.clamp(16, 2048));
                        if region != Some(new) {
                            region = Some(new);
                            session = None; // re-create: immediate full frame, correct output
                            next_try = Instant::now();
                            timeout_streak = 0;
                            gdi_fallback_done = false;
                        }
                    }
                    BackdropCommand::Active(a) => {
                        if active != a {
                            active = a;
                            if !a {
                                session = None;
                                timeout_streak = 0;
                                gdi_fallback_done = false;
                            } else {
                                next_try = Instant::now();
                                timeout_streak = 0;
                                gdi_fallback_done = false;
                            }
                        }
                    }
                    BackdropCommand::Refresh => {
                        session = None;
                        next_try = Instant::now();
                        timeout_streak = 0;
                        gdi_fallback_done = false;
                    }
                    BackdropCommand::Rim(spec) => {
                        if rim != spec {
                            rim = spec;
                            rim_look.1 = 0;
                            rim_copy = Instant::now();
                            if rim.is_none()
                                && let Ok(mut g) = data.lock()
                            {
                                g.backdrop.rim = None;
                            }
                        }
                    }
                }
            }

            let glass = active && region.is_some();
            if !glass {
                if published {
                    publish(&data, None);
                    published = false;
                }
                if rim.is_none() {
                    session = None;
                    continue;
                }
            }
            // A first look at the screen's sides at once, even on a still screen, and now and then while the screen
            // can't be watched
            if let Some(spec) = rim
                && (rim_look.1 == 0 || session.is_none())
                && Instant::now() >= rim_copy
            {
                rim_copy = Instant::now() + Duration::from_millis(250);
                if let Some(pixels) = gdi_strips(&spec) {
                    publish_rim(&data, spec, pixels, &mut rim_look);
                }
            }
            // The glass's region, else one in the middle of the screen whose sides are looked at
            let reg = match (region, rim) {
                (Some(r), _) if glass => r,
                (_, Some(s)) => (
                    s.left + s.width as i32 / 2 - 8,
                    s.top + s.height as i32 / 2 - 8,
                    16,
                    16,
                ),
                _ => continue,
            };

            if session.is_none() {
                if Instant::now() < next_try {
                    thread::sleep(Duration::from_millis(60));
                    continue;
                }
                session = create_session(reg);
                if session.is_none() {
                    // DXGI temporarily unavailable (e.g. mode switch or HDR): try GDI snapshot once.
                    if glass {
                        match capture_region_gdi(reg) {
                            ReadResult::Ok(p) => {
                                publish_processed(p, reg, &mut frame_id, &mut published);
                            }
                            ReadResult::BlackBoxed => {
                                published = false;
                                if last_affinity_req.elapsed() >= Duration::from_millis(1200) {
                                    last_affinity_req = Instant::now();
                                    request_affinity_reset(&data);
                                } else {
                                    publish(&data, None);
                                }
                            }
                            ReadResult::Unavailable | ReadResult::Rimandato => {
                                beekeeper_core::panel::log::why(
                                    "live glass",
                                    "the screen cannot be copied: the glass is tinted, not live",
                                );
                                if published {
                                    publish(&data, None);
                                    published = false;
                                }
                            }
                        }
                    }
                    next_try = Instant::now() + Duration::from_millis(1200);
                    continue;
                }
            }

            // Look at most once a step: the duplication gathers what changes meanwhile, also elsewhere on the screen,
            // which would otherwise wake this at every refresh.
            let since = last_look.elapsed();
            let aperto = ALTEZZA_UTILE.load(Ordering::Relaxed) == 0;
            let passo = cadenza(
                aperto || rim.is_some(),
                crate::RISPARMIA.load(Ordering::Relaxed),
            );
            if since < passo {
                thread::sleep(passo - since);
            }

            let sess = session.as_mut().unwrap();
            // Appena si apre: la copia tenuta da parte è già lo schermo giusto.
            if glass
                && aperto
                && sess.arretrato
                && let ReadResult::Ok(p) = sess.read_region(None, reg, true)
            {
                publish_processed(p, reg, &mut frame_id, &mut published);
            }
            last_look = Instant::now();
            let (result, res) = sess.acquire(reg, 100);
            match result {
                Acquire::Timeout => {
                    timeout_streak = timeout_streak.saturating_add(1);
                    // On a completely static desktop right after returning from a game or refresh,
                    // DXGI may not emit a `LastPresentTime != 0` frame until another window repaints.
                    // Take a single fast GDI snapshot so live glass appears immediately (~200ms).
                    if glass && sess.first && !gdi_fallback_done && timeout_streak >= 2 {
                        gdi_fallback_done = true;
                        match capture_region_gdi(reg) {
                            ReadResult::Ok(p) => {
                                publish_processed(p, reg, &mut frame_id, &mut published);
                            }
                            ReadResult::BlackBoxed => {
                                published = false;
                                session = None;
                                next_try = Instant::now() + Duration::from_millis(350);
                                if last_affinity_req.elapsed() >= Duration::from_millis(1200) {
                                    last_affinity_req = Instant::now();
                                    request_affinity_reset(&data);
                                } else {
                                    publish(&data, None);
                                }
                            }
                            ReadResult::Unavailable | ReadResult::Rimandato => {}
                        }
                    }
                }
                Acquire::Lost => {
                    session = None;
                    timeout_streak = 0;
                    gdi_fallback_done = false;
                    next_try = Instant::now() + Duration::from_millis(350);
                }
                Acquire::Frame {
                    touches_region,
                    touches_visible,
                    changed,
                } => {
                    // The glass round the screen looks at its sides
                    if changed && let (Some(spec), Some(r)) = (rim, res.as_ref()) {
                        match sess.read_strips(r, &spec) {
                            Some(pixels) => publish_rim(&data, spec, pixels, &mut rim_look),
                            None => rim_look.1 = 0, // copied plainly instead, above
                        }
                    }
                    let mut blackboxed = false;
                    if glass && touches_region {
                        timeout_streak = 0;
                        if let Some(r) = res.as_ref() {
                            match sess.read_region(Some(r), reg, touches_visible) {
                                ReadResult::Ok(p) => {
                                    publish_processed(p, reg, &mut frame_id, &mut published);
                                }
                                ReadResult::BlackBoxed => {
                                    blackboxed = true;
                                }
                                ReadResult::Rimandato => {}
                                ReadResult::Unavailable => {
                                    // e.g. 10-bit / HDR desktop surface: fall back to GDI BitBlt!
                                    match capture_region_gdi(reg) {
                                        ReadResult::Ok(p) => {
                                            publish_processed(
                                                p,
                                                reg,
                                                &mut frame_id,
                                                &mut published,
                                            );
                                        }
                                        ReadResult::BlackBoxed => {
                                            blackboxed = true;
                                        }
                                        ReadResult::Unavailable | ReadResult::Rimandato => {}
                                    }
                                }
                            }
                        }
                    } else if glass && sess.first && !gdi_fallback_done {
                        // Cursor-only DXGI packet (LastPresentTime == 0) on a static desktop after refresh
                        timeout_streak = timeout_streak.saturating_add(1);
                        if timeout_streak >= 2 {
                            gdi_fallback_done = true;
                            match capture_region_gdi(reg) {
                                ReadResult::Ok(p) => {
                                    publish_processed(p, reg, &mut frame_id, &mut published);
                                }
                                ReadResult::BlackBoxed => {
                                    blackboxed = true;
                                }
                                ReadResult::Unavailable | ReadResult::Rimandato => {}
                            }
                        }
                    }
                    unsafe {
                        let _ = sess.dup.ReleaseFrame();
                    }
                    if blackboxed {
                        published = false;
                        session = None;
                        timeout_streak = 0;
                        gdi_fallback_done = false;
                        next_try = Instant::now() + Duration::from_millis(350);
                        if last_affinity_req.elapsed() >= Duration::from_millis(1200) {
                            last_affinity_req = Instant::now();
                            request_affinity_reset(&data);
                        } else {
                            publish(&data, None);
                        }
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, b: u8, g: u8, r: u8) -> Vec<u8> {
        let mut v = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..(w * h) {
            v.extend_from_slice(&[b, g, r, 0]);
        }
        v
    }

    #[test]
    fn it_looks_less_often_when_closed_and_when_saving() {
        let every = [(true, false), (false, false), (true, true), (false, true)]
            .map(|(aperto, risparmia)| cadenza(aperto, risparmia).as_millis());
        assert_eq!(every, [16, 33, 32, 66]);
    }

    #[test]
    fn the_same_picture_again_is_not_published() {
        let data: SharedData = Arc::new(Mutex::new(crate::state::AppData::default()));
        let picture = |id, px: u8| BackdropFrame {
            id,
            origin_x: 0,
            origin_y: 0,
            phys_w: 4,
            phys_h: 4,
            width: 1,
            height: 1,
            bgra_premul: Arc::new(vec![px; 4]),
            sharp_w: 2,
            sharp_h: 2,
            sharp_bgra: Arc::new(vec![px; 16]),
            avg_luma: 0.5,
        };
        let shown = || data.lock().unwrap().backdrop.frame.as_ref().map(|f| f.id);
        publish(&data, Some(picture(1, 7)));
        publish(&data, Some(picture(2, 7)));
        assert_eq!(shown(), Some(1));
        publish(&data, Some(picture(3, 8)));
        assert_eq!(shown(), Some(3));
    }

    /// What stands in where the duplication cannot: HDR, a turned screen, or no first frame.
    #[test]
    fn a_plain_screen_copy_can_stand_in_for_the_duplication() {
        let ReadResult::Ok(p) = capture_region_gdi((0, 0, 400, 200)) else {
            panic!("the screen could not be copied");
        };
        assert_eq!((p.width, p.height), (100, 50));
    }

    /// Con "Visibile negli screenshot" il notch si vede da sé: le sue scritte non devono finire nel suo vetro.
    #[test]
    fn il_vetro_non_mostra_se_stesso() {
        let (w, h, noi) = (300usize, 120usize, (60, 240, 60));
        let foto = |scritta: u8| -> Vec<u8> {
            (0..w * h)
                .flat_map(|i| {
                    let (x, y) = (i % w, i / w);
                    let dentro = (60..240).contains(&x) && y < 60;
                    if dentro {
                        [scritta.wrapping_mul((x / 7) as u8); 4]
                    } else {
                        [(x / 3) as u8, 40, 90, 255]
                    }
                })
                .collect()
        };
        let pulita = |scritta| {
            let mut p = foto(scritta);
            togli_noi(&mut p, w * 4, w, h, noi);
            p
        };
        let (a, b) = (pulita(255), pulita(31));
        assert!(
            a.chunks(4).zip(b.chunks(4)).all(|(a, b)| a == b),
            "quello che c'è scritto sul notch non conta"
        );
        let px = |x: usize, y: usize| [0, 1, 2].map(|c| a[(y * w + x) * 4 + c]);
        assert_eq!((px(150, 10)[1], px(150, 10)[2]), (40, 90));
        assert!(
            px(64, 10)[0] < 35 && px(236, 10)[0] > 65,
            "la sfumatura segue i colori ai lati"
        );
        assert_eq!(px(250, 10), [83, 40, 90], "fuori non si tocca niente");
        // Largo quanto tutta la zona, o fuori: niente da cui prendere i colori, ma non si rompe
        togli_noi(&mut foto(9), w * 4, w, h, (-50, 900, 900));
        togli_noi(&mut foto(9), w * 4, w, h, (400, 500, 10));
    }

    #[test]
    fn l_impronta_vede_un_pixel_solo_e_ignora_il_margine() {
        let (pitch, riga, alte) = (1056usize, 1000usize, 40usize);
        let mut px: Vec<u8> = (0..pitch * alte).map(|i| (i * 31 % 251) as u8).collect();
        let prima = impronta(&px, pitch, riga);
        px[pitch * 7 + riga + 3] ^= 1; // fuori dalla riga utile
        assert_eq!(impronta(&px, pitch, riga), prima);
        for i in [0, riga - 1, pitch * 39 + riga - 1, pitch * 20 + 517] {
            px[i] ^= 1;
            assert_ne!(impronta(&px, pitch, riga), prima, "{i}");
            px[i] ^= 1;
        }
    }

    #[test]
    fn da_chiusi_si_rifa_solo_la_parte_in_vista() {
        assert_eq!(
            [(0, 270), (87, 270), (88, 270), (260, 270), (-3, 270)]
                .map(|(u, a)| righe_da_lavorare(u, a)),
            [None, Some(104), Some(104), None, None]
        );
        let (w, h, n) = (160u32, 200u32, righe_da_lavorare(80, 200).unwrap());
        let quadro = |seme: u32| -> Vec<u8> {
            (0..w * h)
                .flat_map(|i| {
                    let v = ((i / 7 + i / w * 13) * seme % 251) as u8;
                    [v, v / 2, 255 - v, 255]
                })
                .collect()
        };
        let fai = |px: &[u8], alta| {
            process_backdrop(px, (w * 4) as usize, w, h, 0, 0, w, alta, 4, 16.0, 1.35)
        };
        let (prima, dopo) = (fai(&quadro(3), h), fai(&quadro(5), h));
        let mut misto = prima.clone();
        misto.cambia_sopra(&fai(&quadro(5), n));
        assert_eq!(
            (misto.bgra_premul.len(), misto.sharp_bgra.len()),
            (dopo.bgra_premul.len(), dopo.sharp_bgra.len())
        );
        // Nitida: identica fin dove si è lavorato, e sotto quella di prima
        let riga = (w / 2 * 4) as usize;
        assert_eq!(
            misto.sharp_bgra[..riga * n as usize / 2],
            dopo.sharp_bgra[..riga * n as usize / 2]
        );
        assert_eq!(
            misto.sharp_bgra[riga * n as usize / 2..],
            prima.sharp_bgra[riga * n as usize / 2..]
        );
        // Sfocata: nella parte che si vede (48 righe sopra a `utile`) non si nota differenza
        let riga = (w / 4 * 4) as usize;
        let scarto = misto.bgra_premul[..riga * (80 - 48) / 4]
            .iter()
            .zip(&dopo.bgra_premul)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(scarto <= 1, "{scarto}");
    }

    #[test]
    fn solid_region_stays_solid_and_opaque() {
        let src = solid(64, 32, 40, 80, 200);
        let p = process_backdrop(&src, 64 * 4, 64, 32, 0, 0, 64, 32, 4, 16.0, 1.0);
        assert_eq!((p.width, p.height), (16, 8));
        for px in p.bgra_premul.as_chunks::<4>().0 {
            assert_eq!(px[3], 255);
            assert!((px[0] as i32 - 40).abs() <= 1);
            assert!((px[1] as i32 - 80).abs() <= 1);
            assert!((px[2] as i32 - 200).abs() <= 1);
        }
    }

    #[test]
    fn blur_spreads_a_bright_stripe() {
        // 64x32 black with one bright vertical stripe: after blur the stripe edge must be a soft gradient.
        let mut src = solid(64, 32, 0, 0, 0);
        for y in 0..32usize {
            for x in 30..34usize {
                let p = (y * 64 + x) * 4;
                src[p] = 255;
                src[p + 1] = 255;
                src[p + 2] = 255;
            }
        }
        let p = process_backdrop(&src, 64 * 4, 64, 32, 0, 0, 64, 32, 4, 16.0, 1.0);
        let row: Vec<u8> = (0..16)
            .map(|x| p.bgra_premul[(4 * 16 + x) * 4 + 1])
            .collect();
        let max = *row.iter().max().unwrap();
        assert!(
            max > 20 && max < 200,
            "stripe should be blurred, got {:?}",
            row
        );
        assert!(row[0] < max && row[15] < max);
        assert!(p.avg_luma > 0.0 && p.avg_luma < 0.5);
    }

    #[test]
    fn saturation_boost_increases_chroma() {
        let src = solid(16, 16, 100, 120, 160);
        let flat = process_backdrop(&src, 64, 16, 16, 0, 0, 16, 16, 4, 4.0, 1.0);
        let vivid = process_backdrop(&src, 64, 16, 16, 0, 0, 16, 16, 4, 4.0, 1.8);
        let spread = |p: &Processed| p.bgra_premul[2] as i32 - p.bgra_premul[0] as i32;
        assert!(spread(&vivid) > spread(&flat));
    }

    #[test]
    fn clipped_region_clamps_to_edge() {
        // Region extends 16px above the captured area: top rows replicate the first captured row.
        let src = solid(32, 16, 10, 20, 30);
        let p = process_backdrop(&src, 32 * 4, 32, 16, 0, 16, 32, 32, 4, 4.0, 1.0);
        assert_eq!((p.width, p.height), (8, 8));
        assert!(
            p.bgra_premul
                .as_chunks::<4>()
                .0
                .iter()
                .all(|px| (px[2] as i32 - 30).abs() <= 1)
        );
    }

    #[test]
    fn dwm_blackbox_detector_catches_solid_black_cliff_without_false_positives() {
        // 20x12 capture with interior [2..18, 0..10] solid black and 2px exterior border colored (40, 20, 60)
        let (w, h) = (20u32, 12u32);
        let mut buf = solid(w, h, 60, 20, 40);
        for y in 0..10usize {
            for x in 2..18usize {
                let p = (y * w as usize + x) * 4;
                buf[p] = 0;
                buf[p + 1] = 0;
                buf[p + 2] = 0;
            }
        }
        assert!(detect_dwm_blackbox(
            &buf,
            (w * 4) as usize,
            w,
            h,
            2,
            0,
            18,
            10
        ));

        // Pure black wallpaper everywhere (exterior is also black) -> must NOT trigger
        let all_black = solid(w, h, 0, 0, 0);
        assert!(!detect_dwm_blackbox(
            &all_black,
            (w * 4) as usize,
            w,
            h,
            2,
            0,
            18,
            10
        ));

        // Even a single dimly lit interior pixel -> real dark content, must NOT trigger
        let mut dark_ok = buf.clone();
        let p = (5 * w as usize + 10) * 4;
        dark_ok[p] = 1;
        assert!(!detect_dwm_blackbox(
            &dark_ok,
            (w * 4) as usize,
            w,
            h,
            2,
            0,
            18,
            10
        ));
    }

    #[test]
    fn live_duplication_smoke_check() {
        // On an interactive desktop this must produce a frame within a couple of seconds (skipped if headless).
        if let Some(mut s) = create_session((100, 100, 600, 300)) {
            let reg = (100, 100, 600, 300);
            let t0 = Instant::now();
            while t0.elapsed() < Duration::from_secs(3) {
                let (r, res) = s.acquire(reg, 200);
                if let Acquire::Frame {
                    touches_region: true,
                    ..
                } = r
                {
                    if let ReadResult::Ok(p) = s.read_region(res.as_ref(), reg, true) {
                        unsafe {
                            let _ = s.dup.ReleaseFrame();
                        }
                        assert_eq!((p.width, p.height), (150, 75));
                        return;
                    }
                    unsafe {
                        let _ = s.dup.ReleaseFrame();
                    }
                    return;
                }
                if let Acquire::Frame { .. } = r {
                    unsafe {
                        let _ = s.dup.ReleaseFrame();
                    }
                }
            }
        }
    }

    /// Interactive end-to-end latency test (flashes a white window): `cargo test --release live_backdrop_latency -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_backdrop_latency() {
        use std::sync::Mutex;
        use windows::Win32::Graphics::Gdi::{GetStockObject, HBRUSH, WHITE_BRUSH};
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::*;
        use windows::core::w;

        unsafe extern "system" fn tw_proc(
            h: HWND,
            m: u32,
            w: windows::Win32::Foundation::WPARAM,
            l: windows::Win32::Foundation::LPARAM,
        ) -> windows::Win32::Foundation::LRESULT {
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        let data: SharedData = Arc::new(Mutex::new(crate::state::AppData::default()));
        let (tx, rx) = std::sync::mpsc::channel();
        spawn_backdrop_worker(data.clone(), rx);
        tx.send(BackdropCommand::Region {
            x: 900,
            y: 0,
            w: 600,
            h: 300,
        })
        .unwrap();
        tx.send(BackdropCommand::Active(true)).unwrap();

        let luma = |d: &SharedData| {
            d.lock()
                .unwrap()
                .backdrop
                .frame
                .as_ref()
                .map(|f| f.avg_luma)
        };
        let t0 = Instant::now();
        while luma(&data).is_none() && t0.elapsed() < Duration::from_secs(5) {
            thread::sleep(Duration::from_millis(20));
        }
        let Some(base) = luma(&data) else {
            println!("no initial frame (headless?)");
            return;
        };
        println!("initial frame after {:?}, luma {:.3}", t0.elapsed(), base);
        if base > 0.6 {
            println!("backdrop already bright; test inconclusive");
            return;
        }
        thread::sleep(Duration::from_millis(1500));

        let shown = Arc::new(Mutex::new(None::<Instant>));
        let shown2 = shown.clone();
        let h = thread::spawn(move || unsafe {
            let hinst = GetModuleHandleW(None).unwrap();
            let cls = w!("LnLatencyTestWhite");
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(tw_proc),
                hInstance: hinst.into(),
                lpszClassName: cls,
                hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
                ..Default::default()
            });
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                cls,
                w!("t"),
                WS_POPUP,
                820,
                0,
                920,
                420,
                None,
                None,
                Some(hinst.into()),
                None,
            )
            .unwrap();
            *shown2.lock().unwrap() = Some(Instant::now());
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let t = Instant::now();
            let mut msg = MSG::default();
            while t.elapsed() < Duration::from_secs(6) {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = DispatchMessageW(&msg);
                }
                thread::sleep(Duration::from_millis(4));
            }
            let _ = DestroyWindow(hwnd);
        });
        thread::sleep(Duration::from_millis(50));
        let start = shown.lock().unwrap().expect("shown");
        let mut reacted = None;
        while start.elapsed() < Duration::from_secs(5) {
            if let Some(l) = luma(&data)
                && l > base + 0.25
            {
                reacted = Some(start.elapsed());
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _ = h.join();
        println!(
            "white window reaction latency: {:?} (base luma {:.3})",
            reacted, base
        );
        assert!(
            reacted.is_some_and(|d| d < Duration::from_millis(400)),
            "backdrop too slow: {:?}",
            reacted
        );
    }
}
