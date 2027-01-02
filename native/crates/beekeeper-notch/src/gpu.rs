//! Motore grafico: Direct3D 11 per il vetro, Direct2D per i contenuti.
//!
//! Il fotogramma finito si rilegge e si consegna con UpdateLayeredWindow, di proposito. Il driver NVIDIA
//! può limitare a 30 fps le app in secondo piano, e il notch lo è sempre: il limite blocca sia le swap
//! chain sia il Commit di DirectComposition (misurato: 33 ms per fotogramma), ma non questa via.
use std::ffi::c_void;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use windows::Win32::Foundation::{COLORREF, HMODULE, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::{IDXGIDevice, IDXGISurface};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{
    ULW_ALPHA, UPDATELAYEREDWINDOWINFO, UpdateLayeredWindowIndirect,
};
use windows::core::{Interface, PCSTR, Result, s};

const HLSL: &str = include_str!("vetro.hlsl");

/// Stesso ordine del cbuffer in vetro.hlsl.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Uniformi {
    pub misc: [f32; 4],
    pub corpo: [f32; 4],
    pub forma: [f32; 4],
    pub collo: [f32; 4],
    pub sfondo: [f32; 4],
    pub aspetto: [f32; 4],
    pub accento: [f32; 4],
    pub cursore: [f32; 4],
    pub onde: [[f32; 4]; 4],
    pub bande: [[f32; 4]; 2],
    pub lobo_a: [f32; 4],
    pub lobo_b: [f32; 4],
    pub pannello: [f32; 4],
    pub compatto: [f32; 4],
    pub chiama: [f32; 4],
    pub tela: [f32; 4],
    pub bolle: [[f32; 4]; crate::animation::BOLLE_MAX],
}

/// Texture su cui Direct2D disegna e che lo shader legge.
pub struct Tela {
    pub srv: Option<ID3D11ShaderResourceView>,
    pub bmp: ID2D1Bitmap1,
}

/// Immagine in memoria che Windows mostra come contenuto della finestra.
struct Schermo {
    hwnd: HWND,
    dc: HDC,
    dib: HBITMAP,
    prima: HGDIOBJ,
    bit: *mut u8,
    lettura: ID3D11Texture2D,
    /// Righe non vuote dell'ultimo fotogramma.
    righe: u32,
}

impl Drop for Schermo {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.prima);
            let _ = DeleteObject(self.dib.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

type Srv = Option<ID3D11ShaderResourceView>;

pub struct Gpu {
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    pub dc: ID2D1DeviceContext,
    pub tele: [Tela; 3],
    finale: ID3D11Texture2D,
    finale_rtv: Option<ID3D11RenderTargetView>,
    vs: Option<ID3D11VertexShader>,
    ps: Option<ID3D11PixelShader>,
    cb: Option<ID3D11Buffer>,
    lin: Option<ID3D11SamplerState>,
    /// Disegna solo dentro a un rettangolo
    taglio: Option<ID3D11RasterizerState>,
    sfondi: [Srv; 4],
    schermo: Option<Schermo>,
    w: u32,
    h: u32,
}

/// A shader made from its bytecode, which is compiled once and kept beside notch.log under the source's hash, so that a
/// later start need not compile it again.
pub(crate) fn shader(
    source: &str,
    entry: PCSTR,
    model: PCSTR,
    make: impl FnMut(&[u8]) -> Result<()>,
) -> Result<()> {
    let folder = beekeeper_core::panel::log::folder();
    kept_shader(folder.as_deref(), source, entry, model, make)
}

fn kept_shader(
    folder: Option<&Path>,
    source: &str,
    entry: PCSTR,
    model: PCSTR,
    mut make: impl FnMut(&[u8]) -> Result<()>,
) -> Result<()> {
    let kept = folder.map(|folder| {
        let mut hash = DefaultHasher::new();
        // SAFETY: names that end with a zero.
        let names = unsafe { (entry.as_bytes(), model.as_bytes()) };
        (source, names).hash(&mut hash);
        folder.join(format!("notch-shader-{:016x}.cso", hash.finish()))
    });
    if let Some(file) = &kept
        && let Ok(bytes) = std::fs::read(file)
        && make(&bytes).is_ok()
    {
        return Ok(());
    }
    let bytes = compila(source, entry, model)?;
    make(&bytes)?;
    if let Some(file) = &kept {
        let _ = std::fs::write(file, &bytes);
    }
    Ok(())
}

fn compila(source: &str, nome: PCSTR, modello: PCSTR) -> Result<Vec<u8>> {
    unsafe {
        let (mut codice, mut errori) = (None, None);
        let r = D3DCompile(
            source.as_ptr() as *const c_void,
            source.len(),
            s!("notch.hlsl"),
            None,
            None,
            nome,
            modello,
            1 << 15, // D3DCOMPILE_OPTIMIZATION_LEVEL3
            0,
            &mut codice,
            Some(&mut errori),
        );
        if let (Err(_), Some(e)) = (&r, &errori) {
            let t =
                std::slice::from_raw_parts(e.GetBufferPointer() as *const u8, e.GetBufferSize());
            eprintln!("shader: {}", String::from_utf8_lossy(t));
        }
        r?;
        let b = codice.unwrap();
        Ok(
            std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize())
                .to_vec(),
        )
    }
}

fn descrizione(w: u32, h: u32, bind: u32) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: bind,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    }
}

impl Gpu {
    pub fn new(factory: &ID2D1Factory1, w: u32, h: u32, dpi: f32) -> Result<Self> {
        unsafe {
            let (mut dev, mut ctx) = (None, None);
            let crea =
                |tipo, dev: &mut Option<ID3D11Device>, ctx: &mut Option<ID3D11DeviceContext>| {
                    D3D11CreateDevice(
                        None,
                        tipo,
                        HMODULE::default(),
                        D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                        Some(&[D3D_FEATURE_LEVEL_11_0]),
                        D3D11_SDK_VERSION,
                        Some(dev),
                        None,
                        Some(ctx),
                    )
                };
            crea(D3D_DRIVER_TYPE_HARDWARE, &mut dev, &mut ctx).or_else(|e| {
                beekeeper_core::panel::log::why(
                    "glass",
                    &format!("no graphics card can draw it ({e}): the processor does"),
                );
                crea(D3D_DRIVER_TYPE_WARP, &mut dev, &mut ctx)
            })?;
            let (dev, ctx) = (dev.unwrap(), ctx.unwrap());
            let dxgi: IDXGIDevice = dev.cast()?;
            let dc = factory
                .CreateDevice(&dxgi)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            dc.SetDpi(dpi, dpi);
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);

            let bind = (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32;
            let tela = || -> Result<Tela> {
                let mut t = None;
                dev.CreateTexture2D(&descrizione(w, h, bind), None, Some(&mut t))?;
                let t: ID3D11Texture2D = t.unwrap();
                let mut srv = None;
                dev.CreateShaderResourceView(&t, None, Some(&mut srv))?;
                let bmp = dc.CreateBitmapFromDxgiSurface(
                    &t.cast::<IDXGISurface>()?,
                    Some(&D2D1_BITMAP_PROPERTIES1 {
                        pixelFormat: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpiX: dpi,
                        dpiY: dpi,
                        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                        ..Default::default()
                    }),
                )?;
                Ok(Tela { srv, bmp })
            };
            let tele = [tela()?, tela()?, tela()?];
            dc.SetTarget(&tele[0].bmp);

            let mut finale = None;
            dev.CreateTexture2D(
                &descrizione(w, h, D3D11_BIND_RENDER_TARGET.0 as u32),
                None,
                Some(&mut finale),
            )?;
            let finale: ID3D11Texture2D = finale.unwrap();
            let mut finale_rtv = None;
            dev.CreateRenderTargetView(&finale, None, Some(&mut finale_rtv))?;

            let (mut vs, mut ps, mut cb, mut lin) = (None, None, None, None);
            shader(HLSL, s!("vs"), s!("vs_5_0"), |b| {
                dev.CreateVertexShader(b, None, Some(&mut vs))
            })?;
            shader(HLSL, s!("ps"), s!("ps_5_0"), |b| {
                dev.CreatePixelShader(b, None, Some(&mut ps))
            })?;
            dev.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: std::mem::size_of::<Uniformi>() as u32,
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut cb),
            )?;
            let mut taglio = None;
            let _ = dev.CreateRasterizerState(
                &D3D11_RASTERIZER_DESC {
                    FillMode: D3D11_FILL_SOLID,
                    CullMode: D3D11_CULL_NONE,
                    DepthClipEnable: true.into(),
                    ScissorEnable: true.into(),
                    ..Default::default()
                },
                Some(&mut taglio),
            );
            dev.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    MaxLOD: f32::MAX,
                    ..Default::default()
                },
                Some(&mut lin),
            )?;
            Ok(Self {
                dev,
                ctx,
                dc,
                tele,
                finale,
                finale_rtv,
                vs,
                ps,
                cb,
                lin,
                taglio,
                sfondi: [None, None, None, None],
                schermo: None,
                w,
                h,
            })
        }
    }

    pub fn dimensioni(&self) -> (i32, i32) {
        (self.w as i32, self.h as i32)
    }

    /// The device and its context, for the glass round the screen's sides.
    pub fn dispositivo(&self) -> (ID3D11Device, ID3D11DeviceContext) {
        (self.dev.clone(), self.ctx.clone())
    }

    fn di_lettura(&self) -> Result<ID3D11Texture2D> {
        let mut d = descrizione(self.w, self.h, 0);
        d.Usage = D3D11_USAGE_STAGING;
        d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        let mut t = None;
        unsafe { self.dev.CreateTexture2D(&d, None, Some(&mut t))? };
        Ok(t.unwrap())
    }

    /// Collega l'uscita a una finestra WS_EX_LAYERED.
    pub fn collega(&mut self, hwnd: HWND) -> Result<()> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: self.w as i32,
                    biHeight: -(self.h as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bit = std::ptr::null_mut();
            let dib = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bit, None, 0)?;
            let prima = SelectObject(dc, dib.into());
            self.schermo = Some(Schermo {
                hwnd,
                dc,
                dib,
                prima,
                bit: bit as *mut u8,
                lettura: self.di_lettura()?,
                righe: self.h,
            });
            Ok(())
        }
    }

    fn carica(&self, px: &[u8], w: u32, h: u32) -> Srv {
        if w == 0 || h == 0 || px.len() < (w * h * 4) as usize {
            return None;
        }
        unsafe {
            let dati = D3D11_SUBRESOURCE_DATA {
                pSysMem: px.as_ptr() as *const c_void,
                SysMemPitch: w * 4,
                SysMemSlicePitch: 0,
            };
            let mut t = None;
            let desc = descrizione(w, h, D3D11_BIND_SHADER_RESOURCE.0 as u32);
            self.dev
                .CreateTexture2D(&desc, Some(&dati), Some(&mut t))
                .ok()?;
            let mut srv = None;
            self.dev
                .CreateShaderResourceView(&t?, None, Some(&mut srv))
                .ok()?;
            srv
        }
    }

    /// Quanto è grande davvero l'immagine: dopo un cambio di dimensione la coppia più vecchia ha ancora quella di prima.
    fn misure(&self, i: usize) -> Option<(u32, u32)> {
        let mut d = D3D11_TEXTURE2D_DESC::default();
        unsafe {
            self.sfondi[i]
                .as_ref()?
                .GetResource()
                .ok()?
                .cast::<ID3D11Texture2D>()
                .ok()?
                .GetDesc(&mut d)
        };
        Some((d.Width, d.Height))
    }

    fn riscrivi(&self, i: usize, (px, w, h): (&[u8], u32, u32)) -> bool {
        // La scheda video legge quanto è grande la sua immagine, non quanto è lungo `px`
        if self.misure(i) != Some((w, h)) || px.len() < (w * h * 4) as usize {
            return false;
        }
        unsafe {
            let Some(t) = self.sfondi[i].as_ref().and_then(|s| s.GetResource().ok()) else {
                return false;
            };
            self.ctx
                .UpdateSubresource(&t, 0, None, px.as_ptr() as *const c_void, w * 4, 0);
            true
        }
    }

    /// Nuovo fotogramma del desktop dietro al notch; il precedente resta per la dissolvenza.
    pub fn nuovo_sfondo(&mut self, soft: (&[u8], u32, u32), sharp: (&[u8], u32, u32)) {
        // Con un video dietro ne arrivano trenta al secondo: si riscrive la coppia più vecchia invece di rifarla
        if self.sfondi[0] != self.sfondi[2] && self.riscrivi(2, soft) && self.riscrivi(3, sharp) {
            self.sfondi.swap(0, 2);
            self.sfondi.swap(1, 3);
            return;
        }
        let a = self.carica(soft.0, soft.1, soft.2);
        let b = self.carica(sharp.0, sharp.1, sharp.2);
        if a.is_none() || b.is_none() {
            return;
        }
        let vecchi = (self.sfondi[0].take(), self.sfondi[1].take());
        self.sfondi = [a.clone(), b.clone(), vecchi.0.or(a), vecchi.1.or(b)];
    }

    /// Compone il fotogramma e lo mostra in `pos`. `righe` = altezza occupata, il resto è vuoto.
    /// Un errore indica dispositivo perso.
    pub fn componi(&mut self, k: &Uniformi, pos: (i32, i32), righe: u32) -> Result<()> {
        unsafe {
            let c = &self.ctx;
            c.UpdateSubresource(
                self.cb.as_ref().unwrap(),
                0,
                None,
                k as *const _ as *const c_void,
                0,
                0,
            );
            c.OMSetRenderTargets(Some(std::slice::from_ref(&self.finale_rtv)), None);
            c.OMSetBlendState(None, None, u32::MAX);
            c.OMSetDepthStencilState(None, 0);
            // Sotto alle righe che si copiano è lavoro che nessuno vede
            let tagliate = self
                .schermo
                .as_ref()
                .filter(|_| self.taglio.is_some())
                .map(|sc| righe.clamp(1, self.h).max(sc.righe));
            c.RSSetState(self.taglio.as_ref().filter(|_| tagliate.is_some()));
            c.RSSetScissorRects(Some(&[RECT {
                left: 0,
                top: 0,
                right: self.w as i32,
                bottom: tagliate.unwrap_or(self.h) as i32,
            }]));
            c.RSSetViewports(Some(&[D3D11_VIEWPORT {
                Width: self.w as f32,
                Height: self.h as f32,
                MaxDepth: 1.0,
                ..Default::default()
            }]));
            c.IASetInputLayout(None);
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(self.vs.as_ref(), None);
            c.GSSetShader(None, None);
            c.PSSetShader(self.ps.as_ref(), None);
            c.PSSetConstantBuffers(0, Some(std::slice::from_ref(&self.cb)));
            c.PSSetSamplers(0, Some(std::slice::from_ref(&self.lin)));
            let s = &self.sfondi;
            c.PSSetShaderResources(
                0,
                Some(&[
                    s[0].clone(),
                    s[1].clone(),
                    s[2].clone(),
                    s[3].clone(),
                    self.tele[0].srv.clone(),
                    self.tele[1].srv.clone(),
                    self.tele[2].srv.clone(),
                ]),
            );
            c.Draw(3, 0);
            const VUOTI: [Option<ID3D11ShaderResourceView>; 7] = [const { None }; 7];
            c.PSSetShaderResources(0, Some(&VUOTI));
            c.OMSetRenderTargets(None, None);

            if let Some(sc) = &mut self.schermo {
                let righe = righe.clamp(1, self.h);
                let tocca = righe.max(sc.righe);
                sc.righe = righe;
                let q = D3D11_BOX {
                    left: 0,
                    top: 0,
                    front: 0,
                    right: self.w,
                    bottom: tocca,
                    back: 1,
                };
                c.CopySubresourceRegion(&sc.lettura, 0, 0, 0, 0, &self.finale, 0, Some(&q));
                let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                c.Map(&sc.lettura, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
                let passo = self.w as usize * 4;
                for y in 0..tocca as usize {
                    let da = (m.pData as *const u8).add(y * m.RowPitch as usize);
                    std::ptr::copy_nonoverlapping(da, sc.bit.add(y * passo), passo);
                }
                c.Unmap(&sc.lettura, 0);
                let sporco = RECT {
                    left: 0,
                    top: 0,
                    right: self.w as i32,
                    bottom: tocca as i32,
                };
                let shown = UpdateLayeredWindowIndirect(
                    sc.hwnd,
                    &UPDATELAYEREDWINDOWINFO {
                        cbSize: std::mem::size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                        pptDst: &POINT { x: pos.0, y: pos.1 },
                        psize: &SIZE {
                            cx: self.w as i32,
                            cy: self.h as i32,
                        },
                        hdcSrc: sc.dc,
                        pptSrc: &POINT::default(),
                        crKey: COLORREF(0),
                        pblend: &BLENDFUNCTION {
                            BlendOp: AC_SRC_OVER as u8,
                            BlendFlags: 0,
                            SourceConstantAlpha: 255,
                            AlphaFormat: AC_SRC_ALPHA as u8,
                        },
                        dwFlags: ULW_ALPHA,
                        prcDirty: &sporco,
                        ..Default::default()
                    },
                );
                if !shown.as_bool() {
                    // Not counted against the glass: a change of display fails one and the next succeeds
                    beekeeper_core::panel::log::why(
                        "glass",
                        &format!(
                            "a frame could not be shown: {}",
                            windows::core::Error::from_thread()
                        ),
                    );
                }
            } else {
                c.Flush();
            }
            self.dev.GetDeviceRemovedReason()
        }
    }

    /// Rilegge il fotogramma finale (BGRA premoltiplicato): solo per il banco di prova.
    #[cfg(test)]
    pub fn leggi(&self) -> Vec<u8> {
        unsafe {
            let t = self.di_lettura().unwrap();
            self.ctx.CopyResource(&t, &self.finale);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx
                .Map(&t, 0, D3D11_MAP_READ, 0, Some(&mut m))
                .unwrap();
            let mut v = Vec::with_capacity((self.w * self.h * 4) as usize);
            for y in 0..self.h as usize {
                let r = (m.pData as *const u8).add(y * m.RowPitch as usize);
                v.extend_from_slice(std::slice::from_raw_parts(r, self.w as usize * 4));
            }
            self.ctx.Unmap(&t, 0);
            v
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_compiled_shader_is_kept_for_the_next_start() {
        let folder = std::env::temp_dir().join(format!("bk-shader-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut made: Vec<Vec<u8>> = Vec::new();
        let mut first = || {
            kept_shader(Some(&folder), HLSL, s!("vs"), s!("vs_5_0"), |b| {
                if b == b"no shader" {
                    return Err(windows::core::Error::empty());
                }
                made.push(b.to_vec());
                Ok(())
            })
            .unwrap();
            let file = std::fs::read_dir(&folder).unwrap().next().unwrap();
            let file = file.unwrap().path();
            let kept = std::fs::read(&file).unwrap();
            (file, kept)
        };
        let (file, compiled) = first();
        // The next start takes the kept bytes as they are
        std::fs::write(&file, b"kept").unwrap();
        let (_, reused) = first();
        // Bytes that make no shader are compiled afresh and kept again
        std::fs::write(&file, b"no shader").unwrap();
        let (_, again) = first();
        std::fs::remove_dir_all(&folder).ok();
        assert_eq!(reused, b"kept");
        assert_eq!(again, compiled);
        assert_eq!(made, [compiled.clone(), b"kept".to_vec(), compiled]);
    }

    /// Rimpicciolendo, la coppia più vecchia resta grande: riscriverla farebbe leggere oltre la fine dei pixel.
    #[test]
    fn lo_sfondo_vecchio_non_si_riscrive_con_misure_nuove() {
        let f: ID2D1Factory1 =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap() };
        let mut g = Gpu::new(&f, 64, 64, 96.0).unwrap();
        let px = vec![0u8; 300 * 200 * 4];
        let manda = |g: &mut Gpu, w: u32, h: u32| {
            let (n, m) = ((w * h * 4) as usize, (w * h) as usize);
            g.nuovo_sfondo((&px[..m], w / 2, h / 2), (&px[..n], w, h));
        };
        for (w, h) in [
            (300, 200),
            (300, 200),
            (300, 200),
            (80, 60),
            (80, 60),
            (80, 60),
            (300, 200),
            (300, 200),
        ] {
            manda(&mut g, w, h);
            assert_eq!(
                (g.misure(0), g.misure(1)),
                (Some((w / 2, h / 2)), Some((w, h)))
            );
        }
    }
}
