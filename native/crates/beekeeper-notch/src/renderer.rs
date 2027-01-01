//! Nucleo del disegno: dispositivo grafico, strumenti di base e composizione del fotogramma.
//! I contenuti veri e propri stanno in `pannelli.rs`.
use std::cell::RefCell;
use std::collections::HashMap;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::Interface;
use windows_numerics::{Matrix3x2, Vector2};

use crate::animation::{FRA_BOLLE, HitId, MotionState, STACCO};
use crate::caratteri::{Caratteri, Lato};
use crate::gpu::{Gpu, Uniformi};
use crate::state::{ActiveTab, AlbumArt, AppData, GlassTheme, NotchStyle};
use crate::theme::*;

#[derive(Clone, Copy, Debug)]
pub struct HitZone {
    pub rect: D2D_RECT_F,
    pub id: HitId,
}

impl HitZone {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        let q = &self.rect;
        if self.id == HitId::TimerAnello {
            // Solo il cerchio, non quello che c'è dentro
            let (r, d) = (
                (q.right - q.left) * 0.5,
                (x - (q.left + q.right) * 0.5).hypot(y - (q.top + q.bottom) * 0.5),
            );
            return (r - 26.0..=r).contains(&d);
        }
        x >= q.left && x <= q.right && y >= q.top && y <= q.bottom
    }
}

pub(crate) struct Copertina {
    id: u64,
    bmp: ID2D1Bitmap,
    pub tl: [u8; 3],
    pub br: [u8; 3],
}

pub struct Renderer {
    factory: ID2D1Factory1,
    pub(crate) gpu: Gpu,
    pub(crate) rt: ID2D1RenderTarget,
    pennello: ID2D1SolidColorBrush,
    pub(crate) tondo: ID2D1StrokeStyle,
    pub(crate) car: Caratteri,
    pub scale: f32,
    /// Quanto sono grandi pillola e pannello rispetto alla tela, che basta per il più grande dei due
    taglie: (f32, f32),
    /// Quella dell'ultimo fotogramma: mentre si apre passa dall'una all'altra
    taglia: f32,
    dpi: f32,
    hwnd: HWND,
    pub(crate) copertina: Option<Copertina>,
    icone_app: RefCell<HashMap<String, Option<ID2D1Bitmap>>>,
    id_sfondo: u64,
    luma: f32,
    pub(crate) alfa: f32,
    pub(crate) ombra_testi: f32,
    pub hit_zones: Vec<HitZone>,
    /// Frames in a row that could not be drawn (a graphics device lost and not back yet).
    pub guasti: u32,
    /// Zona cliccabile in DIP, calcolata sulle forme di arrivo.
    pub area: D2D_RECT_F,
    taglia_area: f32,
    pub scrubber_rect: Option<D2D_RECT_F>,
    pub vol_slider_rect: Option<D2D_RECT_F>,
    /// Il centro dell'anello del timer, se si può girare
    pub anello: Option<(f32, f32)>,
    pub cc_vol_slider_rect: Option<D2D_RECT_F>,
    pub cc_bright_slider_rect: Option<D2D_RECT_F>,
    pub cc_bright_card_rect: Option<D2D_RECT_F>,
    pub cc_mic_slider_rect: Option<D2D_RECT_F>,
    pub cc_app_slider_rects: [Option<(u32, D2D_RECT_F)>; 3],
    /// Where the mixer's app column starts.
    pub mixer_app_x: f32,
    pub visible_notif_ids: [Option<u64>; 5],
    pub ripiano_in_vista: [Option<u64>; 5],
    pub ritagli_in_vista: [Option<u64>; 4],
    pub processi_in_vista: [Option<(std::sync::Arc<str>, crate::processi::Fase)>; 4],
    ritagli: RefCell<HashMap<u64, Option<ID2D1Bitmap>>>,
    bordo: RefCell<Option<ID2D1LinearGradientBrush>>,
}

pub(crate) fn r(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

pub(crate) fn pt(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

fn misto(c: [u8; 3], a: f32) -> [f32; 4] {
    [
        c[0] as f32 / 255.0,
        c[1] as f32 / 255.0,
        c[2] as f32 / 255.0,
        a,
    ]
}

fn morbido(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

type Pezzi = (Gpu, ID2D1RenderTarget, ID2D1SolidColorBrush);

fn prepara(factory: &ID2D1Factory1, dpi: f32) -> windows::core::Result<Pezzi> {
    let s = dpi / 96.0;
    let gpu = Gpu::new(
        factory,
        (CANVAS_W * s).ceil() as u32,
        (CANVAS_H * s).ceil() as u32,
        dpi,
    )?;
    let rt: ID2D1RenderTarget = gpu.dc.cast()?;
    let pennello = unsafe { rt.CreateSolidColorBrush(&bianco(1.0), None)? };
    Ok((gpu, rt, pennello))
}

/// Un pezzo di cerchio; `da` e `a` sono frazioni di giro contate dall'alto. `q` = centro, raggio, spessore.
pub fn arco(
    f: &ID2D1Factory,
    rt: &ID2D1RenderTarget,
    pen: &ID2D1SolidColorBrush,
    stile: &ID2D1StrokeStyle,
    q: [f32; 4],
    da: f32,
    a: f32,
) {
    let [x, y, raggio, spessore] = q;
    let (da, a) = (da.clamp(0.0, 1.0), a.clamp(0.0, 1.0));
    if a - da < 0.004 {
        return;
    }
    unsafe {
        if a - da > 0.996 {
            let e = D2D1_ELLIPSE {
                point: pt(x, y),
                radiusX: raggio,
                radiusY: raggio,
            };
            rt.DrawEllipse(&e, pen, spessore, None);
            return;
        }
        let Ok(p) = f.CreatePathGeometry() else {
            return;
        };
        let Ok(s) = p.Open() else { return };
        let punto = |t: f32| {
            let g = t * std::f32::consts::TAU;
            pt(x + g.sin() * raggio, y - g.cos() * raggio)
        };
        s.BeginFigure(punto(da), D2D1_FIGURE_BEGIN_HOLLOW);
        s.AddArc(&D2D1_ARC_SEGMENT {
            point: punto(a),
            size: D2D_SIZE_F {
                width: raggio,
                height: raggio,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: if a - da > 0.5 {
                D2D1_ARC_SIZE_LARGE
            } else {
                D2D1_ARC_SIZE_SMALL
            },
        });
        s.EndFigure(D2D1_FIGURE_END_OPEN);
        let _ = s.Close();
        rt.DrawGeometry(&p, pen, spessore, stile);
    }
}

/// Estremi tondi.
pub fn tratto_tondo(f: &ID2D1Factory) -> windows::core::Result<ID2D1StrokeStyle> {
    unsafe {
        f.CreateStrokeStyle(
            &D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                miterLimit: 10.0,
                ..Default::default()
            },
            None,
        )
    }
}

impl Renderer {
    pub fn new(dpi: u32, pillola: u32, pannello: u32) -> windows::core::Result<Self> {
        let grande = pillola.max(pannello).max(1);
        let taglie = (
            pillola as f32 / grande as f32,
            pannello as f32 / grande as f32,
        );
        let dpi = (dpi.max(96) as f32 * grande as f32 / 100.0).max(72.0);
        let dpi = dpi.max(72.0);
        unsafe {
            let factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let (gpu, rt, pennello) = prepara(&factory, dpi)?;
            let base: ID2D1Factory = factory.cast()?;
            let tondo = tratto_tondo(&base)?;
            Ok(Self {
                factory,
                gpu,
                rt,
                pennello,
                tondo,
                car: Caratteri::new()?,
                scale: dpi / 96.0,
                taglie,
                taglia: taglie.0,
                taglia_area: taglie.0,
                dpi,
                hwnd: HWND::default(),
                copertina: None,
                icone_app: Default::default(),
                id_sfondo: 0,
                luma: 0.15,
                alfa: 1.0,
                ombra_testi: 0.0,
                hit_zones: Vec::with_capacity(48),
                guasti: 0,
                area: r((CANVAS_W - COMPACT_IDLE_W) * 0.5, 0.0, COMPACT_IDLE_W, 44.0),
                scrubber_rect: None,
                vol_slider_rect: None,
                anello: None,
                cc_vol_slider_rect: None,
                cc_bright_slider_rect: None,
                cc_bright_card_rect: None,
                cc_mic_slider_rect: None,
                cc_app_slider_rects: [None; 3],
                mixer_app_x: 0.0,
                visible_notif_ids: [None; 5],
                ripiano_in_vista: [None; 5],
                ritagli_in_vista: [None; 4],
                processi_in_vista: Default::default(),
                ritagli: Default::default(),
                bordo: Default::default(),
            })
        }
    }

    pub fn collega(&mut self, hwnd: HWND) -> windows::core::Result<()> {
        self.hwnd = hwnd;
        self.gpu.collega(hwnd)
    }

    #[cfg(test)]
    pub fn leggi_pixel(&self) -> Vec<u8> {
        self.gpu.leggi()
    }

    pub fn phys_size(&self) -> (i32, i32) {
        self.gpu.dimensioni()
    }

    /// `dpi` di Windows, e le due dimensioni in percentuale.
    pub fn misura(&mut self, dpi: u32, pillola: u32, pannello: u32) {
        let grande = pillola.max(pannello).max(1);
        self.taglie = (
            pillola as f32 / grande as f32,
            pannello as f32 / grande as f32,
        );
        self.update_dpi(dpi.max(96) as f32 * grande as f32 / 100.0);
    }

    /// Da pixel della finestra a coordinate del disegno.
    pub fn punto(&self, x: i32, y: i32) -> (f32, f32) {
        let (s, c) = (self.scale * self.taglia, CANVAS_W * 0.5);
        (x as f32 / s + c - c / self.taglia, y as f32 / s)
    }

    /// The window pixel of a point of the drawing: the other way of `punto`.
    #[cfg(test)]
    pub(crate) fn pixel(&self, x: f32, y: f32) -> (i32, i32) {
        let (s, c) = (self.scale * self.taglia, CANVAS_W * 0.5);
        (((x - c + c / self.taglia) * s) as i32, (y * s) as i32)
    }

    /// La zona cliccabile in pixel della finestra: sinistra, destra e fondo.
    pub fn area_pixel(&self) -> (i32, i32, i32) {
        let (a, c, f) = (self.area, CANVAS_W * 0.5, self.taglia_area);
        let x = |v: f32| (c + (v - c) * f) * self.scale;
        (
            x(a.left) as i32,
            x(a.right).ceil() as i32,
            (a.bottom * f * self.scale).ceil() as i32,
        )
    }

    fn update_dpi(&mut self, dpi: f32) {
        let dpi = dpi.max(72.0);
        if (dpi - self.dpi).abs() >= 0.5 {
            self.dpi = dpi;
            self.scale = dpi / 96.0;
            self.ricrea();
        }
    }

    /// Dopo un cambio di DPI o la perdita del dispositivo (aggiornamento driver, TDR).
    fn ricrea(&mut self) {
        if let Ok((gpu, rt, pennello)) = prepara(&self.factory, self.dpi) {
            // La vecchia uscita va liberata prima: una finestra accetta un solo bersaglio.
            self.copertina = None;
            self.icone_app.borrow_mut().clear();
            self.ritagli.borrow_mut().clear();
            *self.bordo.borrow_mut() = None;
            self.id_sfondo = 0;
            self.pennello = pennello;
            self.rt = rt;
            self.gpu = gpu;
            if !self.hwnd.0.is_null() {
                let _ = self.gpu.collega(self.hwnd);
            }
        }
    }

    // ── Strumenti ────────────────────────────────────────────────────────────

    pub(crate) fn pen(&self, mut c: D2D1_COLOR_F) -> &ID2D1SolidColorBrush {
        c.a *= self.alfa;
        unsafe { self.pennello.SetColor(&c) };
        &self.pennello
    }

    pub(crate) fn pieno(&self, q: D2D_RECT_F, raggio: f32, c: D2D1_COLOR_F) {
        let rr = D2D1_ROUNDED_RECT {
            rect: q,
            radiusX: raggio,
            radiusY: raggio,
        };
        unsafe { self.rt.FillRoundedRectangle(&rr, self.pen(c)) };
    }

    /// Filo di luce sul bordo, come sul vetro: forte in alto a sinistra, quasi niente a metà, un riflesso in basso a destra.
    pub(crate) fn filo_di_luce(&self, q: D2D_RECT_F, raggio: f32, forza: f32) {
        let mut b = self.bordo.borrow_mut();
        if b.is_none() {
            let p = [(0.0, 0.52), (0.30, 0.10), (0.62, 0.05), (1.0, 0.30)].map(|(position, a)| {
                D2D1_GRADIENT_STOP {
                    position,
                    color: bianco(a),
                }
            });
            *b = unsafe {
                self.rt
                    .CreateGradientStopCollection(&p, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                    .and_then(|s| {
                        self.rt.CreateLinearGradientBrush(
                            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES::default(),
                            None,
                            &s,
                        )
                    })
                    .ok()
            };
        }
        let Some(b) = b.as_ref().filter(|_| self.alfa * forza > 0.01) else {
            return;
        };
        // La luce scende in diagonale con la stessa pendenza su riquadri larghi e stretti
        let (w, h) = (q.right - q.left, q.bottom - q.top);
        let (cx, cy) = (q.left + w * 0.5, q.top + h * 0.5);
        let mezza = (w * 0.28 + h * 0.96) * 0.5;
        unsafe {
            b.SetStartPoint(pt(cx - 0.28 * mezza, cy - 0.96 * mezza));
            b.SetEndPoint(pt(cx + 0.28 * mezza, cy + 0.96 * mezza));
            b.SetOpacity(self.alfa * forza);
            let e = 0.5;
            let rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: q.left + e,
                    top: q.top + e,
                    right: q.right - e,
                    bottom: q.bottom - e,
                },
                radiusX: raggio - e,
                radiusY: raggio - e,
            };
            self.rt.DrawRoundedRectangle(&rr, b, 1.0, None);
        }
    }

    pub(crate) fn cerchio(&self, x: f32, y: f32, raggio: f32, c: D2D1_COLOR_F) {
        let e = D2D1_ELLIPSE {
            point: pt(x, y),
            radiusX: raggio,
            radiusY: raggio,
        };
        unsafe { self.rt.FillEllipse(&e, self.pen(c)) };
    }

    /// Arco da 0 a 1 in senso orario partendo dall'alto.
    pub(crate) fn arco(
        &self,
        x: f32,
        y: f32,
        raggio: f32,
        quota: f32,
        spessore: f32,
        c: D2D1_COLOR_F,
    ) {
        self.arco_da(x, y, raggio, 0.0, quota, spessore, c);
    }

    pub(crate) fn arco_da(
        &self,
        x: f32,
        y: f32,
        raggio: f32,
        da: f32,
        a: f32,
        spessore: f32,
        c: D2D1_COLOR_F,
    ) {
        arco(
            &self.factory,
            &self.rt,
            self.pen(c),
            &self.tondo,
            [x, y, raggio, spessore],
            da,
            a,
        );
    }

    /// Contorno tratteggiato; con `fase` che cresce i trattini camminano.
    pub(crate) fn tratteggio(
        &self,
        q: D2D_RECT_F,
        raggio: f32,
        fase: f32,
        spessore: f32,
        c: D2D1_COLOR_F,
    ) {
        unsafe {
            let Ok(base) = self.factory.cast::<ID2D1Factory>() else {
                return;
            };
            let stile = base.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    dashStyle: D2D1_DASH_STYLE_CUSTOM,
                    dashOffset: fase,
                },
                Some(&[4.0, 4.0]),
            );
            if let Ok(s) = stile {
                let q = D2D1_ROUNDED_RECT {
                    rect: q,
                    radiusX: raggio,
                    radiusY: raggio,
                };
                self.rt.DrawRoundedRectangle(&q, self.pen(c), spessore, &s);
            }
        }
    }

    pub(crate) fn percorso(&self, f: impl Fn(&ID2D1GeometrySink)) -> Option<ID2D1PathGeometry1> {
        unsafe {
            let p = self.factory.CreatePathGeometry().ok()?;
            let s = p.Open().ok()?;
            f(&s);
            s.Close().ok()?;
            Some(p)
        }
    }

    pub(crate) fn testo(
        &self,
        s: &str,
        q: D2D_RECT_F,
        corpo: f32,
        peso: i32,
        lato: Lato,
        c: D2D1_COLOR_F,
    ) {
        self.testo_in(s, q, corpo, peso, lato, false, c);
    }

    pub(crate) fn testo_in(
        &self,
        s: &str,
        q: D2D_RECT_F,
        corpo: f32,
        peso: i32,
        lato: Lato,
        a_capo: bool,
        c: D2D1_COLOR_F,
    ) {
        if s.is_empty() || c.a * self.alfa < 0.004 {
            return;
        }
        let f = self.car.formato(corpo, peso, lato, a_capo);
        let Some(l) = self
            .car
            .impagina(s, &f, q.right - q.left, q.bottom - q.top, peso > 0)
        else {
            return;
        };
        let o = D2D1_DRAW_TEXT_OPTIONS_NONE;
        unsafe {
            if self.ombra_testi > 0.02 {
                self.rt.DrawTextLayout(
                    pt(q.left, q.top + 0.8),
                    &l,
                    self.pen(rgba(6, 8, 20, self.ombra_testi * c.a)),
                    o,
                );
            }
            self.rt
                .DrawTextLayout(pt(q.left, q.top), &l, self.pen(c), o);
        }
    }

    /// Icona per nome, vedi `icone.rs`.
    pub(crate) fn icona(&self, nome: &str, x: f32, y: f32, corpo: f32, c: D2D1_COLOR_F) {
        self.icona_piena(nome, x, y, corpo, c, 0.0);
    }

    /// `pieno` da 0 a 1 riempie il velo dietro al tratto.
    pub(crate) fn icona_piena(
        &self,
        nome: &str,
        x: f32,
        y: f32,
        corpo: f32,
        c: D2D1_COLOR_F,
        pieno: f32,
    ) {
        use crate::icone::Modo;
        let Some((velo, tratto, modo)) = crate::icone::glifo(nome) else {
            return;
        };
        let q = r(x - 60.0, y - 30.0, 120.0, 60.0);
        let mut b = [0u8; 4];
        if modo == Modo::Segno {
            return self.testo(
                tratto.encode_utf8(&mut b),
                q,
                corpo,
                crate::caratteri::SEGNO,
                Lato::Centro,
                c,
            );
        }
        // Il tratto è sottile: un filo più grandi si leggono meglio
        let corpo = corpo * 1.12;
        let k = if modo == Modo::Pieno {
            0.92
        } else {
            0.24 + 0.50 * pieno.clamp(0.0, 1.0)
        };
        if let Some(v) = velo {
            self.testo(
                v.encode_utf8(&mut b),
                q,
                corpo,
                crate::caratteri::ICONA,
                Lato::Centro,
                D2D1_COLOR_F { a: c.a * k, ..c },
            );
        }
        self.testo(
            tratto.encode_utf8(&mut b),
            q,
            corpo,
            crate::caratteri::ICONA,
            Lato::Centro,
            c,
        );
    }

    /// Esegue `f` con una scala e una rotazione attorno a un punto.
    pub(crate) fn attorno(&self, x: f32, y: f32, scala: f32, angolo: f32, f: impl FnOnce()) {
        if (scala - 1.0).abs() < 0.001 && angolo.abs() < 0.001 {
            return f();
        }
        unsafe {
            let mut prima = Matrix3x2::default();
            self.rt.GetTransform(&mut prima);
            let (s, c) = angolo.sin_cos();
            let (a, b) = (c * scala, s * scala);
            let m = Matrix3x2 {
                M11: a,
                M12: b,
                M21: -b,
                M22: a,
                M31: x - x * a + y * b,
                M32: y - x * b - y * a,
            };
            self.rt.SetTransform(&(m * prima));
            f();
            self.rt.SetTransform(&prima);
        }
    }

    pub(crate) fn zona(&mut self, ok: bool, q: D2D_RECT_F, id: HitId) {
        if ok {
            self.hit_zones.push(HitZone { rect: q, id });
        }
    }

    fn bitmap(&self, px: &[u8], w: u32, h: u32) -> Option<ID2D1Bitmap> {
        if w == 0 || h == 0 || px.len() < (w * h * 4) as usize {
            return None;
        }
        let p = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        unsafe {
            self.rt
                .CreateBitmap(
                    D2D_SIZE_U {
                        width: w,
                        height: h,
                    },
                    Some(px.as_ptr() as *const _),
                    w * 4,
                    &p,
                )
                .ok()
        }
    }

    /// Miniatura di un'immagine copiata, tutta dentro il riquadro.
    pub(crate) fn miniatura(
        &self,
        id: u64,
        m: &crate::appunti::Miniatura,
        q: D2D_RECT_F,
        raggio: f32,
    ) {
        let b = self
            .ritagli
            .borrow_mut()
            .entry(id)
            .or_insert_with(|| self.bitmap(&m.px, m.w, m.h))
            .clone();
        if let Some(b) = b {
            self.immagine(&b, q, raggio);
        }
    }

    pub(crate) fn immagine(&self, bmp: &ID2D1Bitmap, q: D2D_RECT_F, raggio: f32) {
        unsafe {
            let d = bmp.GetSize();
            let (w, h) = (q.right - q.left, q.bottom - q.top);
            // Riempie il riquadro senza deformare
            let k = (w / d.width).max(h / d.height);
            let m = Matrix3x2 {
                M11: k,
                M12: 0.0,
                M21: 0.0,
                M22: k,
                M31: q.left + (w - d.width * k) * 0.5,
                M32: q.top + (h - d.height * k) * 0.5,
            };
            let bp = D2D1_BITMAP_BRUSH_PROPERTIES {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            };
            let br = D2D1_BRUSH_PROPERTIES {
                opacity: self.alfa,
                transform: m,
            };
            if let Ok(b) = self.rt.CreateBitmapBrush(bmp, Some(&bp), Some(&br)) {
                self.rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: q,
                        radiusX: raggio,
                        radiusY: raggio,
                    },
                    &b,
                );
            }
        }
    }

    /// Disegna `f` tagliato lungo un rettangolo stondato.
    pub(crate) fn dentro(&self, q: D2D_RECT_F, raggio: f32, f: impl FnOnce()) {
        unsafe {
            let forma = self
                .factory
                .CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT {
                    rect: q,
                    radiusX: raggio,
                    radiusY: raggio,
                });
            let Ok(forma) = forma.and_then(|g| g.cast::<ID2D1Geometry>()) else {
                return f();
            };
            let mut p = D2D1_LAYER_PARAMETERS {
                contentBounds: q,
                geometricMask: std::mem::ManuallyDrop::new(Some(forma)),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS_NONE,
            };
            self.rt.PushLayer(&p, None);
            std::mem::ManuallyDrop::drop(&mut p.geometricMask);
            f();
            self.rt.PopLayer();
        }
    }

    pub(crate) fn disegna_copertina(&self, q: D2D_RECT_F, raggio: f32, tinta: [u8; 3]) {
        if let Some(c) = &self.copertina {
            self.immagine(&c.bmp, q, raggio);
        } else {
            self.pieno(q, raggio, col(tinta, 0.35));
            let h = q.bottom - q.top;
            self.icona(
                "music-notes",
                (q.left + q.right) * 0.5,
                (q.top + q.bottom) * 0.5,
                h * 0.5,
                bianco(0.9),
            );
        }
    }

    /// Icona vera dell'app; finché manca, un quadrato colorato con un simbolo.
    pub(crate) fn icona_app(&self, chiave: &str, q: D2D_RECT_F, tinta: [u8; 3], simbolo: &str) {
        let chiave = &*crate::iconapp::vera(chiave);
        let pronta = self.icone_app.borrow().get(chiave).cloned();
        let bmp = pronta.unwrap_or_else(|| match crate::iconapp::chiedi(chiave) {
            None => None,
            Some(px) => {
                let b = px.and_then(|p| self.bitmap(&p, crate::iconapp::DIM, crate::iconapp::DIM));
                let mut tutte = self.icone_app.borrow_mut();
                if tutte.len() >= crate::iconapp::QUANTE {
                    tutte.clear();
                }
                tutte.insert(chiave.to_string(), b.clone());
                b
            }
        });
        if let Some(b) = bmp {
            self.immagine(&b, q, 0.0);
        } else {
            let h = q.bottom - q.top;
            self.pieno(q, h * 0.26, col(tinta, 0.92));
            self.icona(
                simbolo,
                (q.left + q.right) * 0.5,
                (q.top + q.bottom) * 0.5,
                h * 0.56,
                bianco(1.0),
            );
        }
    }

    fn aggiorna_copertina(&mut self, art: Option<&AlbumArt>) {
        let Some(a) = art else {
            self.copertina = None;
            return;
        };
        if self.copertina.as_ref().is_some_and(|c| c.id == a.id) {
            return;
        }
        if let Some(bmp) = self.bitmap(&a.bgra_premul, a.width, a.height) {
            let media = |x0: u32, y0: u32| {
                let (mut s, mut n) = ([0u32; 3], 0u32);
                for y in (y0..y0 + a.height / 2).step_by(4) {
                    for x in (x0..x0 + a.width / 2).step_by(4) {
                        let i = ((y * a.width + x) * 4) as usize;
                        for (c, v) in s.iter_mut().enumerate() {
                            *v += a.bgra_premul[i + 2 - c] as u32;
                        }
                        n += 1;
                    }
                }
                s.map(|v| (v / n.max(1)) as u8)
            };
            self.copertina = Some(Copertina {
                id: a.id,
                bmp,
                tl: media(0, 0),
                br: media(a.width / 2, a.height / 2),
            });
        }
    }

    // ── Fotogramma ───────────────────────────────────────────────────────────

    #[allow(clippy::too_many_arguments)]
    pub fn render_and_present(
        &mut self,
        win_x: i32,
        win_y: i32,
        tab: ActiveTab,
        notif_open: bool,
        mixer_open: bool,
        app_vol: Option<(u32, f32)>,
        m: &MotionState,
        d: &AppData,
    ) {
        self.hit_zones.clear();
        self.scrubber_rect = None;
        self.vol_slider_rect = None;
        self.anello = None;
        self.cc_vol_slider_rect = None;
        self.cc_bright_slider_rect = None;
        self.cc_bright_card_rect = None;
        self.cc_mic_slider_rect = None;
        self.cc_app_slider_rects = [None; 3];
        self.visible_notif_ids = [None; 5];
        self.ripiano_in_vista = [None; 5];
        self.ritagli_in_vista = [None; 4];
        self.processi_in_vista = Default::default();
        // Le immagini tolte dagli appunti non devono restare in memoria
        self.ritagli.borrow_mut().retain(|id, _| {
            d.appunti.iter().any(|a| a.id == *id)
                || m.evento
                    .as_ref()
                    .and_then(|e| e.mini.as_ref())
                    .is_some_and(|x| x.0 == *id)
        });
        self.aggiorna_copertina(d.media.album_art.as_ref());

        // Pillola e pannello hanno ognuno la sua misura. Il disegno non lo sa: si ingrandisce tutto insieme, attorno al centro in alto
        let taglia = {
            let (a, b) = self.taglie;
            a + (b - a) * m.expand_t.pos.clamp(0.0, 1.0)
        };
        self.taglia = taglia;
        let centro = CANVAS_W * 0.5;
        let (scala_vera, sposta) = (self.scale * taglia, centro - centro / taglia);
        let ingrandita = Matrix3x2 {
            M11: taglia,
            M12: 0.0,
            M21: 0.0,
            M22: taglia,
            M31: centro * (1.0 - taglia),
            M32: 0.0,
        };

        let mut k = Uniformi {
            tela: [
                taglia / CANVAS_W,
                taglia / CANVAS_H,
                centro * (1.0 - taglia) / CANVAS_W,
                0.0,
            ],
            ..Default::default()
        };
        let sfondo = d.backdrop.frame.as_ref().filter(|_| d.backdrop.available);
        if let Some(f) = sfondo {
            if f.id != self.id_sfondo {
                self.id_sfondo = f.id;
                self.luma = f.avg_luma;
                self.gpu.nuovo_sfondo(
                    (&f.bgra_premul, f.width, f.height),
                    (&f.sharp_bgra, f.sharp_w, f.sharp_h),
                );
            }
            let s = scala_vera;
            k.sfondo = [
                (f.origin_x - win_x) as f32 / s + sposta,
                (f.origin_y - win_y) as f32 / s,
                s / f.phys_w as f32,
                s / f.phys_h as f32,
            ];
        }
        let fume = d.config.glass_theme == GlassTheme::Smoked;
        let chiaro = ((self.luma - 0.40) / 0.40).clamp(0.0, 1.0);
        self.ombra_testi = if fume {
            0.30 * chiaro
        } else {
            0.16 + 0.44 * chiaro
        };
        k.aspetto = [
            m.backdrop_fade,
            self.luma,
            fume as u8 as f32,
            sfondo.is_some() as u8 as f32,
        ];

        // Sagoma
        let cx = CANVAS_W * 0.5 + m.lean.pos;
        let w = m.w.pos.clamp(120.0, CANVAS_W - 12.0);
        let h = m.h.pos.clamp(24.0, CANVAS_H - 22.0);
        let alto = m.top_y.pos.max(0.0);
        let attaccato = d.config.style == NotchStyle::BezelNotch;
        let sporge = if attaccato { 60.0 } else { 0.0 };
        let (sx, dx, basso) = (cx - w * 0.5, cx + w * 0.5, alto + h);
        k.misc = [sposta, 0.0, scala_vera, m.phase];
        k.corpo = [
            cx,
            (alto - sporge + basso) * 0.5,
            w * 0.5,
            (h + sporge) * 0.5,
        ];
        k.forma = [
            m.bottom_r.pos.max(8.0),
            if attaccato { m.ear_r.pos * 1.7 } else { 0.0 },
            sporge,
            if fume { 1.0 } else { 0.85 },
        ];

        // Bolle: nascono dentro la pillola, si allungano, si staccano e si mettono in fila
        let by = alto + h * 0.5;
        let pieno = (h * 0.5).min(24.0);
        let bolle: Vec<(f32, f32, f32)> = m
            .bolle
            .iter()
            .zip(HitId::BOLLE)
            .map(|(b, id)| {
                let t = b.t.pos.clamp(0.0, 1.15);
                // Sotto al mouse si gonfia appena: si capisce qual è
                let br = pieno * (0.55 + 0.45 * t.min(1.0)) * (1.0 + 0.07 * m.hover[id as usize]);
                let (da, a) = (
                    -pieno * 0.55 - 6.0,
                    STACCO + pieno + b.posto.pos * (pieno * 2.0 + FRA_BOLLE),
                );
                (
                    if b.lato < 0.0 {
                        sx - da - (a - da) * t
                    } else {
                        dx + da + (a - da) * t
                    },
                    br,
                    t,
                )
            })
            .collect();
        for (b, (bx, br, bt)) in k.bolle.iter_mut().zip(&bolle) {
            *b = [*bx, by, *br, 24.0 - 19.0 * bt.min(1.0)];
        }
        k.misc[1] = bolle.len() as f32;
        // Collo che lega la goccia al bordo dello schermo mentre cade
        let ct = m.drop_neck_t;
        k.collo = if !attaccato && ct < 1.0 {
            [cx, alto + 4.0, 20.0 - 30.0 * ct.powf(0.7), 15.0]
        } else {
            [0.0, 0.0, -9.0, 0.0]
        };

        let acc = vivo(m.current_accent());
        let arrivo = if m.notif_wave_t < 1.0 {
            (1.0 - m.notif_wave_t) * (m.notif_wave_t * 9.0).min(1.0)
        } else {
            0.0
        };
        let exp = m.expand_t.pos.clamp(0.0, 1.0);
        k.accento = misto(acc, (m.onda * (0.34 - 0.20 * exp)).max(arrivo * 1.1));
        k.bande[0] = [m.eq_bars[0], m.eq_bars[1], m.eq_bars[2], m.eq_bars[3]];
        k.bande[1] = [
            m.eq_bars[4].max(arrivo),
            m.onda * 1.5 * (1.0 - exp),
            0.0,
            0.0,
        ];
        // The voice: a halo that swells with it, and its levels rippling the lower edge.
        let voce = m.voce_t.pos.clamp(0.0, 1.0);
        if voce > 0.004 {
            use crate::view::VoiceState;
            let (ripple, glow) = match d.voce.state {
                VoiceState::Listening => (6.0, 0.55 + 0.45 * m.livello),
                VoiceState::Speaking => (4.0, 0.55),
                VoiceState::Thinking => (3.0, 0.45),
                VoiceState::Open => (0.0, 0.30),
                VoiceState::Idle => (0.0, 0.22),
            };
            k.accento[3] = k.accento[3].max(voce * glow);
            let mix = |a: f32, b: f32| a + (b - a) * voce;
            let w = &m.onde_voce;
            k.bande[0] = std::array::from_fn(|i| mix(k.bande[0][i], w[i]));
            k.bande[1] = [
                mix(k.bande[1][0], w[4]),
                mix(k.bande[1][1], ripple),
                0.0,
                0.0,
            ];
        }
        // A pannello aperto resta un filo: lì c'è già scritto chi aspetta
        // Su uno sfondo chiaro l'arancio pastello non si vede: più è chiaro, più si carica
        let ambra = [0, 1, 2].map(|i| {
            (ARANCIO[i] as f32 + ([255.0, 122.0, 0.0][i] - ARANCIO[i] as f32) * chiaro) as u8
        });
        k.chiama = misto(ambra, m.luce_attesa() * (1.0 - 0.65 * exp));
        k.cursore = [
            m.cursor_x.pos,
            m.cursor_y.pos,
            m.cursor_glow.pos.clamp(0.0, 1.0),
            0.0,
        ];
        for (o, rp) in k.onde.iter_mut().zip(&m.ripples) {
            *o = [rp.x, rp.y, if rp.active { rp.t } else { 1.0 }, rp.forza];
        }
        if let Some(c) = &self.copertina {
            let a = 0.14 + 0.16 * exp;
            k.lobo_a = misto(c.tl, a);
            k.lobo_b = misto(c.br, a * 0.9);
        }

        // Contenuti: ognuno sulla sua tela, le transizioni le fa lo shader
        let rivela = m.rivela.pos.clamp(0.0, 1.0);
        let compatto = 1.0 - morbido(0.0, 0.42, rivela);
        let hud = m.hud_t.pos.clamp(0.0, 1.0);
        // Se la pillola resta intera non c'è niente da scambiare
        let scambio = if m.piano > 0.0 {
            0.0
        } else {
            hud * (1.0 - hud) * 4.0
        };
        let tr = if m.prev_tab == tab {
            1.0
        } else {
            m.tab_trans_t.pos.clamp(0.0, 1.0)
        };
        let scala = (w / EXPANDED_W).clamp(0.5, 1.03);
        k.compatto = [
            compatto,
            (1.0 - compatto) * 9.0 + scambio * 5.0,
            1.0 + 0.22 * (1.0 - compatto),
            0.0,
        ];
        k.pannello = [rivela, tr, m.tab_dir, alto + 44.0 * scala];

        let tele = [0, 1, 2].map(|i| self.gpu.tele[i].bmp.clone());
        let dc = self.gpu.dc.clone();
        let vuoto = D2D1_COLOR_F::default();
        unsafe {
            dc.BeginDraw();
            dc.SetTransform(&Matrix3x2::identity());
            if compatto > 0.004 {
                dc.SetTarget(&tele[2]);
                dc.Clear(Some(&vuoto));
                dc.SetTransform(&ingrandita);
                let a = 1.0 - morbido(0.0, 0.55, hud);
                // The voice takes the pill's place.
                let coperto = 1.0 - morbido(0.0, 0.5, voce);
                // Dove finisce la pillola: sotto, se c'è, sta la riga di chi aspetta
                let mezzo = if m.piano > 0.0 {
                    basso.min(alto + m.piano)
                } else {
                    basso
                };
                if coperto <= 0.004 {
                } else if m.piano > 0.0 {
                    let gioco = if d.media.playing && d.config.musica_davanti {
                        0.0
                    } else {
                        ((w - crate::voci::larga_pillola(d)) * 0.5).max(0.0)
                    };
                    self.alfa = coperto;
                    self.pillola(sx + gioco, dx - gioco, alto, mezzo, m, d);
                } else if a > 0.004 {
                    let a = a * coperto;
                    self.alfa = a;
                    // Col mouse su una bolla la pillola racconta di cosa si tratta
                    let su = (0..bolle.len())
                        .filter(|i| bolle[*i].2 > 0.5)
                        .max_by(|a, b| {
                            m.hover[HitId::BOLLE[*a] as usize]
                                .total_cmp(&m.hover[HitId::BOLLE[*b] as usize])
                        });
                    let sb = su.map_or(0.0, |i| m.hover[HitId::BOLLE[i] as usize]);
                    if sb < 0.99 {
                        self.alfa = a * (1.0 - sb);
                        self.pillola(sx, dx, alto, basso, m, d);
                    }
                    if let Some(i) = su.filter(|_| sb > 0.01) {
                        self.alfa = a * sb;
                        self.sbircia(&m.bolle[i], sx, dx, alto, basso, d);
                    }
                    for (i, (bx, br, bt)) in bolle.iter().enumerate() {
                        // Le più lontane passano davanti alle altre: il disegno compare quando sono quasi arrivate
                        let da = 0.35 + 0.2 * m.bolle[i].posto.pos.clamp(0.0, 1.0);
                        if *bt > da {
                            self.alfa = a * ((bt - da) / (0.85 - da)).min(1.0);
                            self.satellite(&m.bolle[i], *bx, by, *br, m, d);
                        }
                        // Si prende anche nel vetro attorno, fino al bordo dello schermo: in alto non serve mirare
                        let mezzo = pieno + FRA_BOLLE * 0.5;
                        self.zona(
                            *bt > 0.6 && m.bolle[i].t.target > 0.5 && exp < 0.1,
                            r(bx - mezzo, 0.0, mezzo * 2.0, by + pieno + 6.0),
                            HitId::BOLLE[i],
                        );
                    }
                }
                let a = morbido(0.40, 1.0, hud) * coperto;
                if a > 0.004 {
                    self.alfa = a;
                    if m.piano > 0.0 {
                        self.richieste(
                            sx,
                            dx,
                            mezzo,
                            basso,
                            exp < 0.25 && m.hud_remaining > 0.0,
                            m,
                        );
                    } else {
                        self.avviso(sx, dx, alto, basso, exp < 0.25, m, d);
                    }
                }
                let a = morbido(0.35, 1.0, voce);
                if a > 0.004 {
                    self.alfa = a;
                    self.disegna_voce(sx, dx, alto, basso, m, d);
                }
            }
            if rivela > 0.004 {
                let base = Matrix3x2 {
                    M11: scala,
                    M12: 0.0,
                    M21: 0.0,
                    M22: scala,
                    M31: cx * (1.0 - scala),
                    M32: alto * (1.0 - scala),
                } * ingrandita;
                if tr < 0.995 {
                    dc.SetTarget(&tele[1]);
                    dc.Clear(Some(&vuoto));
                    dc.SetTransform(&base);
                    self.alfa = 1.0 - m.notif_panel_t.pos.clamp(0.0, 1.0);
                    self.scheda(m.prev_tab, false, cx, alto, mixer_open, app_vol, m, d);
                }
                dc.SetTarget(&tele[0]);
                dc.SetTransform(&Matrix3x2::identity());
                dc.Clear(Some(&vuoto));
                dc.SetTransform(&base);
                self.alfa = 1.0;
                self.pannello(cx, alto, tab, notif_open, mixer_open, app_vol, m, d);
            }
            self.alfa = 1.0;
            let ok = dc.EndDraw(None, None).is_ok();
            if !ok
                || self
                    .gpu
                    .componi(&k, (win_x, win_y), ((basso + 34.0) * scala_vera) as u32)
                    .is_err()
            {
                self.guasti = self.guasti.saturating_add(1);
                self.ricrea();
            } else {
                self.guasti = 0;
            }
        }

        // Zona cliccabile: segue le forme di arrivo, così il cursore non "esce" a metà animazione
        let (tw, th) = (m.w.target.max(w.min(m.w.target + 1.0)), m.h.target);
        let aperto = m.expand_t.target > 0.5;
        let pad = if aperto { 10.0 } else { 1.0 };
        let mut a = D2D_RECT_F {
            left: CANVAS_W * 0.5 - tw * 0.5 - pad,
            top: 0.0,
            right: CANVAS_W * 0.5 + tw * 0.5 + pad,
            bottom: m.top_y.target + th + pad,
        };
        if !aperto {
            let [sinistra, destra] = m.ingombro_bolle(th.min(48.0) + FRA_BOLLE);
            a.left -= sinistra;
            a.right += destra;
        }
        // Se si vede negli screenshot finisce anche nella nostra cattura: il vetro deve sapere dove, com'è adesso e
        // dove sta andando, ombra e bagliore compresi
        const ATTORNO: f32 = 30.0;
        let meta = (w.max(tw) * 0.5 + m.lean.pos.abs())
            .max(CANVAS_W * 0.5 - a.left)
            .max(a.right - CANVAS_W * 0.5)
            + ATTORNO;
        let sotto = (basso.max(a.bottom) + ATTORNO) * scala_vera;
        let [sx, dx] = [CANVAS_W * 0.5 - meta, CANVAS_W * 0.5 + meta]
            .map(|x| ((CANVAS_W * 0.5 + (x - CANVAS_W * 0.5) * taglia) * self.scale) as i32);
        crate::monitors::backdrop::noi(d.config.capturable.then_some([sx, dx, sotto as i32]));

        self.area = a;
        self.taglia_area = if aperto { self.taglie.1 } else { self.taglie.0 };

        // Da chiusi e fermi il vetro mostra solo la striscia in alto (48 = quanto pescano sfocatura e lente)
        let fermi = m.h.is_at_rest() && m.top_y.is_at_rest() && m.expand_t.is_at_rest();
        let utile = if aperto || !fermi {
            0
        } else {
            ((a.bottom + 48.0) * scala_vera) as i32
        };
        crate::monitors::backdrop::altezza_utile(utile);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_timer_ring_takes_the_mouse_on_its_band_only() {
        let rect = D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: 100.0,
            bottom: 100.0,
        };
        let ring = HitZone {
            rect,
            id: HitId::TimerAnello,
        };
        assert!(ring.contains(50.0, 5.0));
        assert!(!ring.contains(50.0, 30.0));
        assert!(!ring.contains(50.0, 50.0));
        let button = HitZone {
            rect,
            id: HitId::PinToggle,
        };
        assert!(button.contains(50.0, 50.0));
    }
}
