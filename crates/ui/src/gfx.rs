use windows::Foundation::Size;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::Win32::Foundation::{HMODULE, POINT};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_BOX,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter, IDXGIAdapter1, IDXGIDevice, IDXGIFactory6,
    DXGI_GPU_PREFERENCE_MINIMUM_POWER,
};
use windows::Win32::System::WinRT::Composition::{
    ICompositionDrawingSurfaceInterop, ICompositorInterop,
};
use windows::UI::Composition::{CompositionDrawingSurface, CompositionGraphicsDevice, Compositor};
use windows_core::{Interface, Result};

pub struct HardwareDevice {
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
}

// SAFETY: the D3D device is free-threaded; the immediate context is handed off
// once and only used by the caller after the worker has finished initialization.
unsafe impl Send for HardwareDevice {}

#[derive(Clone)]
pub struct Gfx {
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    graphics: CompositionGraphicsDevice,
}

thread_local! {
    static SHARED: std::cell::RefCell<Option<Gfx>> = const { std::cell::RefCell::new(None) };
}

impl Gfx {
    pub fn shared(comp: &Compositor) -> Result<Gfx> {
        if let Some(g) = SHARED.with(|c| c.borrow().clone()) {
            return Ok(g);
        }
        let g = Self::new(comp)?;
        SHARED.with(|c| *c.borrow_mut() = Some(g.clone()));
        Ok(g)
    }

    pub fn new(comp: &Compositor) -> Result<Gfx> {
        Self::with_hardware(comp, std::env::var_os("AZR_GFX").is_some_and(|v| v == "hw"))
    }

    pub fn new_hardware(comp: &Compositor) -> Result<Gfx> {
        Self::with_hardware(comp, true)
    }

    pub fn hardware_on_worker() -> Result<std::sync::mpsc::Receiver<Result<HardwareDevice>>> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("azr-live-gfx".into())
            .spawn(move || {
                use windows::Win32::System::Com::{
                    CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED,
                };
                if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_err() } {
                    let _ = tx.send(Err(windows_core::Error::empty()));
                    return;
                }
                let device = create_hardware_device();
                unsafe { CoUninitialize() };
                let _ = tx.send(device);
            })
            .map_err(|_| windows_core::Error::empty())?;
        Ok(rx)
    }

    pub fn from_hardware(comp: &Compositor, prepared: HardwareDevice) -> Result<Gfx> {
        let interop: ICompositorInterop = comp.cast()?;
        let graphics = unsafe { interop.CreateGraphicsDevice(&prepared.device)? };
        Ok(Gfx {
            device: prepared.device,
            ctx: prepared.ctx,
            graphics,
        })
    }

    fn with_hardware(comp: &Compositor, prefer_hw: bool) -> Result<Gfx> {
        let prepared = if prefer_hw {
            // On laptops with two GPUs the default one can be the discrete GPU, whose
            // driver alone costs tens of MB and ~20 threads; the screen runs on the
            // power-saving GPU anyway.
            create_low_power_device()
                .or_else(|_| create_device(D3D_DRIVER_TYPE_HARDWARE))
                .or_else(|_| create_device(D3D_DRIVER_TYPE_WARP))?
        } else {
            create_device(D3D_DRIVER_TYPE_WARP)
                .or_else(|_| create_device(D3D_DRIVER_TYPE_HARDWARE))?
        };
        Self::from_hardware(
            comp,
            HardwareDevice {
                device: prepared.0,
                ctx: prepared.1,
            },
        )
    }

    pub fn d3d_device(&self) -> Result<windows::Graphics::DirectX::Direct3D11::IDirect3DDevice> {
        let dxgi: IDXGIDevice = self.device.cast()?;
        let insp = unsafe {
            windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?
        };
        insp.cast()
    }

    pub fn new_surface(&self, w: u32, h: u32) -> Result<CompositionDrawingSurface> {
        self.graphics.CreateDrawingSurface(
            Size {
                Width: w as f32,
                Height: h as f32,
            },
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            DirectXAlphaMode::Premultiplied,
        )
    }

    pub fn copy_into(
        &self,
        surface: &CompositionDrawingSurface,
        tex: &ID3D11Texture2D,
        w: u32,
        h: u32,
        patch: Option<&Patch>,
    ) -> Result<()> {
        let cur = surface.SizeInt32()?;
        if cur.Width != w as i32 || cur.Height != h as i32 {
            surface.Resize(windows::Graphics::SizeInt32 {
                Width: w as i32,
                Height: h as i32,
            })?;
        }
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        unsafe {
            let mut offset = POINT::default();
            let dest: ID3D11Texture2D = interop.BeginDraw(None, &mut offset)?;
            let src = D3D11_BOX {
                left: 0,
                top: 0,
                front: 0,
                right: w,
                bottom: h,
                back: 1,
            };
            self.ctx.CopySubresourceRegion(
                &dest,
                0,
                offset.x as u32,
                offset.y as u32,
                0,
                tex,
                0,
                Some(&src),
            );
            if let Some(p) = patch.filter(|p| p.fits(w, h)) {
                let (x, y) = (
                    offset.x as u32 + w - p.from_right,
                    offset.y as u32 + p.from_top,
                );
                let region = D3D11_BOX {
                    left: x,
                    top: y,
                    front: 0,
                    right: x + p.w,
                    bottom: y + p.h,
                    back: 1,
                };
                let pixels = p.bgra.as_ptr() as *const _;
                self.ctx
                    .UpdateSubresource(&dest, 0, Some(&region), pixels, p.w * 4, 0);
            }
            interop.EndDraw()?;
        }
        Ok(())
    }

    pub fn surface_from_bgra(
        &self,
        w: u32,
        h: u32,
        bgra: &[u8],
    ) -> Result<CompositionDrawingSurface> {
        debug_assert_eq!(bgra.len(), (w * h * 4) as usize);
        let surface = self.graphics.CreateDrawingSurface(
            Size {
                Width: w as f32,
                Height: h as f32,
            },
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            DirectXAlphaMode::Premultiplied,
        )?;
        self.fill_surface(&surface, w, h, bgra)?;
        Ok(surface)
    }

    /// Replaces the whole content of a `w`×`h` surface made by this device.
    pub fn fill_surface(
        &self,
        surface: &CompositionDrawingSurface,
        w: u32,
        h: u32,
        bgra: &[u8],
    ) -> Result<()> {
        debug_assert_eq!(bgra.len(), (w * h * 4) as usize);
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        unsafe {
            let mut offset = POINT::default();
            let tex: ID3D11Texture2D = interop.BeginDraw(None, &mut offset)?;
            let region = D3D11_BOX {
                left: offset.x as u32,
                top: offset.y as u32,
                front: 0,
                right: offset.x as u32 + w,
                bottom: offset.y as u32 + h,
                back: 1,
            };
            self.ctx
                .UpdateSubresource(&tex, 0, Some(&region), bgra.as_ptr() as *const _, w * 4, 0);
            interop.EndDraw()?;
        }
        Ok(())
    }
}

fn create_hardware_device() -> Result<HardwareDevice> {
    let (device, ctx) = create_low_power_device()
        .or_else(|_| create_device(D3D_DRIVER_TYPE_HARDWARE))
        .or_else(|_| create_device(D3D_DRIVER_TYPE_WARP))?;
    Ok(HardwareDevice { device, ctx })
}

fn create_low_power_device() -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let adapter: IDXGIAdapter1 = unsafe {
        let factory: IDXGIFactory6 = CreateDXGIFactory1()?;
        factory.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_MINIMUM_POWER)?
    };
    create_device_on(Some(&adapter.cast()?), D3D_DRIVER_TYPE_UNKNOWN)
}

fn create_device(
    kind: windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE,
) -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    create_device_on(None, kind)
}

fn create_device_on(
    adapter: Option<&IDXGIAdapter>,
    kind: windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE,
) -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let mut device = None;
    let mut ctx = None;
    unsafe {
        D3D11CreateDevice(
            adapter,
            kind,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut ctx),
        )?;
    }
    Ok((
        device.ok_or(windows_core::Error::empty())?,
        ctx.ok_or(windows_core::Error::empty())?,
    ))
}

/// Pixels laid over the top right corner of a live picture (premultiplied).
pub struct Patch {
    pub from_right: u32,
    pub from_top: u32,
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u32>,
}

impl Patch {
    fn fits(&self, w: u32, h: u32) -> bool {
        self.w > 0
            && self.w <= self.from_right
            && self.from_right <= w
            && self.from_top + self.h <= h
            && self.bgra.len() == (self.w * self.h) as usize
    }
}
