//! While Beekeeper is awake, the screen's sides are the notch's liquid glass: a bead of clear glass that bends and
//! softens what is behind it, lit along its lip, swaying with the voices. A window over the whole screen that clicks
//! pass through and that never takes the keyboard, left out of captures so that it never sees itself; nothing is drawn
//! while off.

use std::ffi::c_void;
use std::sync::Arc;
use std::time::Instant;

use windows::Win32::Foundation::{
    COLORREF, E_NOTIMPL, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::{
    IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIFactory2, IDXGIOutput, IDXGISwapChain1,
};
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Error, GUID, HRESULT, Interface, Result, s, w};

use crate::backdrop::set_capture_exclusion;
use crate::gpu::shader;

const HLSL: &str = include_str!("rim.hlsl");

/// The bead's thickness at rest, in DIP; the voices make it up to twice as thick.
const THICK: f32 = 13.0;
/// There within a tenth of a second, and gone gently.
const IN_SECS: f32 = 0.09;
const OUT_SECS: f32 = 0.6;
/// About sixty frames a second, on any screen.
const FRAME_SECS: f32 = 0.012;

/// The shader's constants: time, presence, level, live; the screen's size, the thickness; where the strip starts.
type Uniforms = [f32; 12];

/// What the glass looks at: a screen of the virtual desktop, and how deep from its sides (physical pixels).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spec {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub depth: u32,
}

impl Spec {
    /// The glass's view of the screen `screen` at `dpi`.
    pub fn new(screen: RECT, dpi: u32) -> Self {
        let scale = dpi as f32 / 96.0;
        Self {
            left: screen.left,
            top: screen.top,
            width: (screen.right - screen.left).max(16) as u32,
            height: (screen.bottom - screen.top).max(16) as u32,
            // The thickest bead, and how far in its lip looks
            depth: (THICK * scale * 4.5).ceil() as u32,
        }
    }

    /// The four sides it looks at: x, y, width, height from the screen's top left; top and bottom hold the corners.
    pub fn strips(&self) -> [[u32; 4]; 4] {
        let (w, h) = (self.width, self.height);
        let d = self.depth.min(w / 2).min(h / 2);
        [
            [0, 0, w, d],
            [0, h - d, w, d],
            [0, d, d, h - 2 * d],
            [w - d, d, d, h - 2 * d],
        ]
    }

    /// The bytes of the four strips one after another, BGRA.
    pub fn bytes(&self) -> usize {
        self.strips()
            .iter()
            .map(|&[_, _, w, h]| w as usize * h as usize * 4)
            .sum()
    }
}

/// What is behind the glass now: the strips of `spec` one after another, BGRA. `seq` tells one look from the next.
pub struct Behind {
    pub seq: u64,
    pub spec: Spec,
    pub pixels: Vec<u8>,
}

impl std::fmt::Debug for Behind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Behind {{ seq: {}, spec: {:?} }}", self.seq, self.spec)
    }
}

/// The shader, drawing the glass into any target over a picture of what is behind.
struct Paint {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    uniforms: ID3D11Buffer,
    sampler: ID3D11SamplerState,
}

/// A screen-sized picture of what is behind, of which only the strips are ever written.
struct Picture {
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    size: (u32, u32),
}

impl Paint {
    fn new(device: ID3D11Device, context: ID3D11DeviceContext) -> Result<Self> {
        let (mut vs, mut ps, mut uniforms, mut sampler) = (None, None, None, None);
        // SAFETY: the shaders' bytecode and descriptions that match their use.
        unsafe {
            shader(HLSL, s!("vs"), s!("vs_5_0"), |b| {
                device.CreateVertexShader(b, None, Some(&mut vs))
            })?;
            shader(HLSL, s!("ps"), s!("ps_5_0"), |b| {
                device.CreatePixelShader(b, None, Some(&mut ps))
            })?;
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: size_of::<Uniforms>() as u32,
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut uniforms),
            )?;
            device.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    ComparisonFunc: D3D11_COMPARISON_NEVER,
                    MaxLOD: f32::MAX,
                    ..Default::default()
                },
                Some(&mut sampler),
            )?;
        }
        Ok(Self {
            device,
            context,
            vs: vs.ok_or_else(Error::empty)?,
            ps: ps.ok_or_else(Error::empty)?,
            uniforms: uniforms.ok_or_else(Error::empty)?,
            sampler: sampler.ok_or_else(Error::empty)?,
        })
    }

    fn picture(&self, (w, h): (u32, u32)) -> Result<Picture> {
        let desc = D3D11_TEXTURE2D_DESC {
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
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            ..Default::default()
        };
        let (mut texture, mut view) = (None, None);
        // SAFETY: a plain description, and a view of the texture made.
        unsafe {
            self.device
                .CreateTexture2D(&desc, None, Some(&mut texture))?;
            let texture = texture.ok_or_else(Error::empty)?;
            self.device
                .CreateShaderResourceView(&texture, None, Some(&mut view))?;
            Ok(Picture {
                texture,
                view: view.ok_or_else(Error::empty)?,
                size: (w, h),
            })
        }
    }

    /// The strips of `behind` into their places.
    fn write(&self, picture: &Picture, behind: &Behind) {
        if picture.size != (behind.spec.width, behind.spec.height)
            || behind.pixels.len() < behind.spec.bytes()
        {
            return;
        }
        let mut from = 0;
        for [x, y, w, h] in behind.spec.strips() {
            let size = w as usize * h as usize * 4;
            if size > 0 {
                let place = D3D11_BOX {
                    left: x,
                    top: y,
                    front: 0,
                    right: x + w,
                    bottom: y + h,
                    back: 1,
                };
                // SAFETY: the box lies in the texture, and its rows are within the strip's bytes.
                unsafe {
                    self.context.UpdateSubresource(
                        &picture.texture,
                        0,
                        Some(&place),
                        behind.pixels[from..from + size].as_ptr().cast(),
                        w * 4,
                        0,
                    );
                }
            }
            from += size;
        }
    }

    fn target(&self, texture: &ID3D11Texture2D) -> Result<ID3D11RenderTargetView> {
        let mut view = None;
        // SAFETY: a texture of this device made to be drawn into.
        unsafe {
            self.device
                .CreateRenderTargetView(texture, None, Some(&mut view))?
        };
        view.ok_or_else(Error::empty)
    }

    fn draw(
        &self,
        target: &ID3D11RenderTargetView,
        (w, h): (u32, u32),
        behind: &ID3D11ShaderResourceView,
        uniforms: &Uniforms,
    ) {
        let c = &self.context;
        // SAFETY: objects of this device; the uniforms are as large as their buffer.
        unsafe {
            c.UpdateSubresource(
                &self.uniforms,
                0,
                None,
                uniforms as *const _ as *const c_void,
                0,
                0,
            );
            c.OMSetRenderTargets(Some(&[Some(target.clone())]), None);
            c.OMSetBlendState(None, None, u32::MAX);
            c.RSSetState(None);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT {
                Width: w as f32,
                Height: h as f32,
                MaxDepth: 1.0,
                ..Default::default()
            }]));
            c.IASetInputLayout(None);
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(&self.vs, None);
            c.GSSetShader(None, None);
            c.PSSetShader(&self.ps, None);
            c.PSSetConstantBuffers(0, Some(&[Some(self.uniforms.clone())]));
            c.PSSetShaderResources(0, Some(&[Some(behind.clone())]));
            c.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            c.Draw(3, 0);
            c.PSSetShaderResources(0, Some(&[None]));
            c.OMSetRenderTargets(None, None);
        }
    }
}

/// One side of the screen on it: its swap chain, and where it starts.
struct Side {
    swap: IDXGISwapChain1,
    target: ID3D11RenderTargetView,
    origin: (i32, i32),
    size: (u32, u32),
}

pub struct Rim {
    paint: Paint,
    window: HWND,
    composition: IDCompositionDevice,
    _target: IDCompositionTarget,
    root: IDCompositionVisual,
    sides: Vec<(IDCompositionVisual, Side)>,
    picture: Option<Picture>,
    seen: u64,
    screen: RECT,
    thickness: f32,
    on: bool,
    shown: bool,
    presence: f32,
    level: f32,
    time: f32,
    last: Option<Instant>,
    /// Frames drawn, which the tests time.
    #[cfg(test)]
    frames: u32,
}

impl Rim {
    #[cfg(test)]
    pub fn frames(&self) -> u32 {
        self.frames
    }

    /// Hidden until `set`.
    pub fn new(device: ID3D11Device, context: ID3D11DeviceContext) -> Result<Self> {
        let dxgi: IDXGIDevice = device.cast()?;
        let composition = composition(&dxgi)?;
        let paint = Paint::new(device, context)?;
        let window = window()?;
        // Before it ever shows: the screen behind it is seen without it
        set_capture_exclusion(window, true);
        let (target, root) = match compose(&composition, window) {
            Ok(composed) => composed,
            Err(e) => {
                // SAFETY: made above, on this thread.
                let _ = unsafe { DestroyWindow(window) };
                return Err(e);
            }
        };
        Ok(Self {
            paint,
            window,
            composition,
            _target: target,
            root,
            sides: Vec::new(),
            picture: None,
            seen: 0,
            screen: RECT::default(),
            thickness: THICK,
            on: false,
            shown: false,
            presence: 0.0,
            level: 0.0,
            time: 0.0,
            last: None,
            #[cfg(test)]
            frames: 0,
        })
    }

    /// Whether frames are wanted: on, or still fading away.
    pub fn busy(&self) -> bool {
        self.shown
    }

    /// Shows the glass round `screen` at `dpi`, just behind the window `above`, or lets it fade away.
    pub fn set(&mut self, on: bool, screen: RECT, dpi: u32, above: HWND) -> Result<()> {
        self.on = on;
        if !on || (self.shown && screen == self.screen) {
            return Ok(());
        }
        self.thickness = THICK * dpi as f32 / 96.0;
        self.fit(screen)?;
        if !self.shown {
            // Seen from the first frame, which is drawn at once; not with an old picture of the screen
            (self.presence, self.level, self.last, self.seen) = (0.35, 0.0, None, 0);
            self.shown = true;
        }
        let (w, h) = (screen.right - screen.left, screen.bottom - screen.top);
        // SAFETY: windows of this thread.
        unsafe {
            SetWindowPos(
                self.window,
                Some(above),
                screen.left,
                screen.top,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        }
    }

    /// A swap chain for each side of `screen`, as deep as the thickest bead and its shadow.
    fn fit(&mut self, screen: RECT) -> Result<()> {
        let (w, h) = (
            (screen.right - screen.left).max(16),
            (screen.bottom - screen.top).max(16),
        );
        let depth = ((self.thickness * 3.5).ceil() as i32 + 1)
            .min(w / 2)
            .min(h / 2);
        self.screen = screen;
        let places = [
            ((0, 0), (w, depth)),
            ((0, h - depth), (w, depth)),
            ((0, depth), (depth, (h - 2 * depth).max(1))),
            ((w - depth, depth), (depth, (h - 2 * depth).max(1))),
        ]
        .map(|(origin, (w, h))| (origin, (w as u32, h as u32)));
        if self.sides.len() == places.len()
            && self
                .sides
                .iter()
                .zip(places)
                .all(|((_, side), place)| (side.origin, side.size) == place)
        {
            return Ok(());
        }
        // SAFETY: visuals of this composition device.
        unsafe { self.root.RemoveAllVisuals()? };
        self.sides.clear();
        for (origin, size) in places {
            let side = self.side(origin, size)?;
            // SAFETY: as above; the swap chain is the visual's picture.
            unsafe {
                let visual = self.composition.CreateVisual()?;
                visual.SetContent(&side.swap)?;
                visual.SetOffsetX2(origin.0 as f32)?;
                visual.SetOffsetY2(origin.1 as f32)?;
                self.root
                    .AddVisual(&visual, true, None::<&IDCompositionVisual>)?;
                self.sides.push((visual, side));
            }
        }
        // SAFETY: as above.
        unsafe { self.composition.Commit() }
    }

    fn side(&self, origin: (i32, i32), size: (u32, u32)) -> Result<Side> {
        let dxgi: IDXGIDevice = self.paint.device.cast()?;
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: size.0,
            Height: size.1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            ..Default::default()
        };
        // SAFETY: the glass's device and a description of a composition swap chain.
        unsafe {
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let swap = factory.CreateSwapChainForComposition(
                &self.paint.device,
                &desc,
                None::<&IDXGIOutput>,
            )?;
            let buffer: ID3D11Texture2D = swap.GetBuffer(0)?;
            let target = self.paint.target(&buffer)?;
            Ok(Side {
                swap,
                target,
                origin,
                size,
            })
        }
    }

    /// Draws the next frame when one is due, `level` being how loud the voices are and `behind` what the screen shows
    /// along its sides; hides once faded away.
    pub fn draw(&mut self, level: f32, behind: Option<&Arc<Behind>>) -> Result<()> {
        if !self.shown {
            return Ok(());
        }
        let now = Instant::now();
        let passed = self.last.map(|last| now.duration_since(last).as_secs_f32());
        if passed.is_some_and(|dt| dt < FRAME_SECS) {
            return Ok(());
        }
        self.last = Some(now);
        let dt = passed.unwrap_or(0.0).min(0.1);
        let step = if self.on {
            dt / IN_SECS
        } else {
            -dt / OUT_SECS
        };
        self.presence = (self.presence + step).clamp(0.0, 1.0);
        if !self.on && self.presence <= 0.0 {
            self.shown = false;
            // SAFETY: a window of this thread.
            let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
            return Ok(());
        }
        self.level += (level.clamp(0.0, 1.0) - self.level) * (dt * 10.0).min(1.0);
        self.time += dt;
        let (w, h) = (
            (self.screen.right - self.screen.left).max(16) as u32,
            (self.screen.bottom - self.screen.top).max(16) as u32,
        );
        if self.picture.as_ref().is_none_or(|p| p.size != (w, h)) {
            self.picture = Some(self.paint.picture((w, h))?);
            self.seen = 0;
        }
        let Some(picture) = &self.picture else {
            return Ok(());
        };
        if let Some(behind) =
            behind.filter(|b| b.seq != self.seen && picture.size == (b.spec.width, b.spec.height))
        {
            self.paint.write(picture, behind);
            self.seen = behind.seq;
        }
        let p = self.presence;
        let eased = p * p * (3.0 - 2.0 * p);
        let live = if self.seen == 0 { 0.0 } else { 1.0 };
        for (_, side) in &self.sides {
            let uniforms = [
                self.time,
                eased,
                self.level,
                live,
                w as f32,
                h as f32,
                self.thickness,
                0.0,
                side.origin.0 as f32,
                side.origin.1 as f32,
                0.0,
                0.0,
            ];
            self.paint
                .draw(&side.target, side.size, &picture.view, &uniforms);
            // SAFETY: the frame just drawn; shown at the next refresh without waiting for it.
            unsafe { side.swap.Present(0, DXGI_PRESENT(0)).ok()? };
        }
        #[cfg(test)]
        {
            self.frames += 1;
        }
        Ok(())
    }
}

impl Drop for Rim {
    fn drop(&mut self) {
        // SAFETY: made by this thread, which drops it.
        let _ = unsafe { DestroyWindow(self.window) };
    }
}

/// The window's picture in DirectComposition: a root for the four sides.
fn compose(
    composition: &IDCompositionDevice,
    window: HWND,
) -> Result<(IDCompositionTarget, IDCompositionVisual)> {
    // SAFETY: a window of this thread, and objects of this composition device.
    unsafe {
        let target = composition.CreateTargetForHwnd(window, true)?;
        let root = composition.CreateVisual()?;
        target.SetRoot(&root)?;
        Ok((target, root))
    }
}

/// DirectComposition from System32 only: a dll beside the app is not ours to run.
fn composition(dxgi: &IDXGIDevice) -> Result<IDCompositionDevice> {
    type Create = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;
    // SAFETY: the function has this signature; what it gives is a composition device.
    unsafe {
        let dcomp = LoadLibraryExW(w!("dcomp.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        let create = GetProcAddress(dcomp, s!("DCompositionCreateDevice"))
            .ok_or_else(|| Error::from_hresult(E_NOTIMPL))?;
        let create = std::mem::transmute::<unsafe extern "system" fn() -> isize, Create>(create);
        let mut device = std::ptr::null_mut();
        create(dxgi.as_raw(), &IDCompositionDevice::IID, &mut device).ok()?;
        Ok(IDCompositionDevice::from_raw(device))
    }
}

/// Over everything, click-through, never active, without a surface of its own.
fn window() -> Result<HWND> {
    // SAFETY: a class of this process and a window of it, on this thread.
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("BeekeeperRim");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        });
        let window = CreateWindowExW(
            WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
                | WS_EX_TRANSPARENT
                | WS_EX_LAYERED
                | WS_EX_NOREDIRECTIONBITMAP,
            class,
            w!("Beekeeper screen glass"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance),
            None,
        )?;
        // A layered window is drawn only once its alpha is set; 255 adds none of its own.
        SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA)?;
        Ok(window)
    }
}

unsafe extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: passes the message on as it came.
    unsafe { DefWindowProcW(h, m, w, l) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::Renderer;

    /// A desktop to look at: a grey page with dark lines of "text" and a ruled left column.
    fn desktop((w, h): (u32, u32)) -> Vec<u8> {
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let ink = (y % 12 < 4 && (x / 7) % 5 != 0) || x % 16 < 3;
                let g = if ink { 40 } else { 176 };
                px.extend([g, g, g, 255]);
            }
        }
        px
    }

    impl Paint {
        /// The glass over `behind` (a whole screen, BGRA) off screen, premultiplied BGRA.
        fn shot(
            &self,
            (w, h): (u32, u32),
            behind: &Behind,
            uniforms: &Uniforms,
        ) -> Result<Vec<u8>> {
            let picture = self.picture((w, h))?;
            self.write(&picture, behind);
            let mut desc = D3D11_TEXTURE2D_DESC {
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
                BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                ..Default::default()
            };
            let (mut drawn, mut read) = (None, None);
            // SAFETY: plain descriptions; the mapped rows are read within their pitch.
            unsafe {
                self.device.CreateTexture2D(&desc, None, Some(&mut drawn))?;
                desc.Usage = D3D11_USAGE_STAGING;
                desc.BindFlags = 0;
                desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                self.device.CreateTexture2D(&desc, None, Some(&mut read))?;
                let (drawn, read) = (
                    drawn.ok_or_else(Error::empty)?,
                    read.ok_or_else(Error::empty)?,
                );
                self.draw(&self.target(&drawn)?, (w, h), &picture.view, uniforms);
                self.context.CopyResource(&read, &drawn);
                let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                self.context
                    .Map(&read, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
                let row = w as usize * 4;
                let mut pixels = Vec::with_capacity(row * h as usize);
                for y in 0..h as usize {
                    let from = (mapped.pData as *const u8).add(y * mapped.RowPitch as usize);
                    pixels.extend_from_slice(std::slice::from_raw_parts(from, row));
                }
                self.context.Unmap(&read, 0);
                Ok(pixels)
            }
        }
    }

    #[test]
    fn the_glass_round_the_screen_bends_what_is_behind_and_has_no_colour_of_its_own() {
        let _shared = crate::ALONE
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let renderer = Renderer::new(96, 100, 100).expect("renderer");
        let (device, context) = renderer.gpu.dispositivo();
        let paint = Paint::new(device, context).expect("the glass's shader");
        let (w, h) = (640u32, 360u32);
        let screen = desktop((w, h));
        let spec = Spec::new(
            RECT {
                left: 0,
                top: 0,
                right: w as i32,
                bottom: h as i32,
            },
            96,
        );
        let mut pixels = Vec::new();
        for [x, y, sw, sh] in spec.strips() {
            for row in y..y + sh {
                let from = ((row * w + x) * 4) as usize;
                pixels.extend_from_slice(&screen[from..from + (sw * 4) as usize]);
            }
        }
        let behind = Behind {
            seq: 1,
            spec,
            pixels,
        };
        let shot = |time: f32, level: f32, live: f32| {
            let uniforms = [
                time, 1.0, level, live, w as f32, h as f32, THICK, 0.0, 0.0, 0.0, 0.0, 0.0,
            ];
            paint.shot((w, h), &behind, &uniforms).expect("drawn")
        };
        let (rest, loud, later, blind) = (
            shot(0.0, 0.0, 1.0),
            shot(0.0, 1.0, 1.0),
            shot(0.5, 0.0, 1.0),
            shot(0.0, 0.0, 0.0),
        );
        let at = |p: &[u8], x: u32, y: u32| {
            let i = ((y * w + x) * 4) as usize;
            [p[i], p[i + 1], p[i + 2], p[i + 3]]
        };
        // Clear in the middle, solid glass along each side
        let middle = at(&rest, w / 2, h / 2)[3];
        let sides = [(w / 2, 3), (w / 2, h - 4), (3, h / 2), (w - 4, h / 2)]
            .map(|(x, y)| at(&rest, x, y)[3]);
        // No colour: every pixel of the glass is as grey as what is behind
        let tinted = rest
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0].abs_diff(p[1]) > 2 || p[1].abs_diff(p[2]) > 2)
            .count();
        // Bent and softened: along the top the lines behind are not where they were, and less sharp
        let glass_row = |p: &[u8], y: u32| -> Vec<i32> {
            (w / 4..w * 3 / 4)
                .map(|x| i32::from(at(p, x, y)[1]))
                .collect()
        };
        let behind_row = |y: u32| -> Vec<i32> {
            (w / 4..w * 3 / 4)
                .map(|x| i32::from(screen[((y * w + x) * 4 + 1) as usize]))
                .collect()
        };
        let moved: usize = (2..11)
            .map(|y| {
                glass_row(&rest, y)
                    .iter()
                    .zip(behind_row(y))
                    .filter(|(a, b)| (**a - *b).abs() > 30)
                    .count()
            })
            .sum();
        let steps = |row: &[i32]| {
            row.windows(2)
                .map(|p| (p[1] - p[0]).abs())
                .max()
                .unwrap_or(0)
        };
        let (sharp, soft) = (steps(&behind_row(5)), steps(&glass_row(&rest, 5)));
        let bright = rest
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 200 && p[1] > 215)
            .count();
        // It sways, and swells with the voices
        let solid = |p: &[u8]| p.as_chunks::<4>().0.iter().filter(|p| p[3] > 200).count();
        let (still, swollen) = (solid(&rest), solid(&loud));
        let swayed = rest
            .as_chunks::<4>()
            .0
            .iter()
            .zip(later.as_chunks::<4>().0)
            .filter(|(a, b)| a[3].abs_diff(b[3]) > 100)
            .count();
        // Without the screen, only a faint frost
        let frost = at(&blind, w / 2, 6)[3];
        let line = format!(
            "the screen's glass: {sides:?} along the sides, {middle} in the middle, {tinted} tinted pixels, \
             {moved} pixels bent along the top, steps {sharp} behind and {soft} through it, {bright} lit, \
             {still} pixels of glass and {swollen} with the voice, {swayed} swayed in 0.5 s, frost {frost}"
        );
        let ok = middle == 0
            && sides.iter().all(|&a| a == 255)
            && tinted == 0
            && moved > 300
            && soft < sharp * 3 / 4
            && bright > 200
            && swollen > still * 5 / 4
            && swayed > 200
            && (10..160).contains(&frost);
        let state = if ok { "seen" } else { "FAILED" };
        println!("notch {state} B18: {line}");
        if let Some(dir) = crate::banco::pictures() {
            // Over the desktop, at rest and with a loud voice
            let mut out = Vec::with_capacity(((w * 2 + 12) * h * 4) as usize);
            for y in 0..h {
                for x in 0..w * 2 + 12 {
                    let (p, x) = match x {
                        x if x < w => (&rest, x),
                        x if x >= w + 12 => (&loud, x - w - 12),
                        _ => {
                            out.extend([255, 255, 255, 255]);
                            continue;
                        }
                    };
                    let g = at(p, x, y);
                    let under = &screen[((y * w + x) * 4) as usize..][..4];
                    let keep = 255 - u32::from(g[3]);
                    let over =
                        |c: u8, u: u8| (u32::from(c) + u32::from(u) * keep / 255).min(255) as u8;
                    out.extend([
                        over(g[2], under[2]),
                        over(g[1], under[1]),
                        over(g[0], under[0]),
                        255,
                    ]);
                }
            }
            crate::banco::save(&dir, "screen-glass", &out, ((w * 2 + 12) as i32, h as i32));
        }
        assert!(ok, "{line}");
    }
}
