use crate::gfx::{Gfx, Patch};
use std::time::Instant;
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::UI::Composition::CompositionDrawingSurface;
use windows_core::{Interface, Result};

// Every buffer is as large as the window (12 MB for one of 2400x1260), for
// each card, also while the window stands still. `poll` hands the frame back
// at once, so the next one always finds the buffer free.
const FRAME_POOL_BUFFERS: i32 = 1;

/// Asked once: the WinRT activation behind it is slow and the answer never changes.
pub fn supported() -> bool {
    static SUPPORTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SUPPORTED.get_or_init(|| GraphicsCaptureSession::IsSupported().unwrap_or(false))
}

pub struct Capture {
    hwnd: isize,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    device: IDirect3DDevice,
    size: SizeInt32,
    pub surface: CompositionDrawingSurface,
    pub has_frame: bool,
    /// Drawn over every frame.
    pub patch: Option<Patch>,
    frame_count: u64,
    last_frame_at: Option<Instant>,
}

/// A capture opened off the UI thread, waiting for its drawing surface
/// (`finish`, on the UI thread). Opening one blocks ~100 ms in Windows
/// (CreateForWindow, StartCapture): on the UI thread that froze Azr each time
/// a window went into the queue.
pub struct Opened {
    hwnd: isize,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    device: IDirect3DDevice,
    size: SizeInt32,
    /// Became a `Capture`, which closes the session itself.
    handed_over: bool,
}

/// Closing waits for Windows (80-250 ms measured for a few cards), so it
/// happens on a worker. The device goes along: the last one to let go of it
/// pays for its shutdown, and that must not be the UI thread either.
fn close_later(
    session: &GraphicsCaptureSession,
    pool: &Direct3D11CaptureFramePool,
    device: &IDirect3DDevice,
) {
    struct Closing(
        GraphicsCaptureSession,
        Direct3D11CaptureFramePool,
        #[allow(dead_code)] IDirect3DDevice,
    );
    // SAFETY: agile WinRT objects, see `Opened`.
    unsafe impl Send for Closing {}
    let closing = Closing(session.clone(), pool.clone(), device.clone());
    crate::closer::later(move || {
        let closing = closing;
        let _ = closing.0.Close();
        let _ = closing.1.Close();
    });
}

impl Drop for Opened {
    /// Never finished (the window left the queue meanwhile): stop capturing.
    fn drop(&mut self) {
        if !self.handed_over {
            close_later(&self.session, &self.pool, &self.device);
        }
    }
}

// SAFETY: the WinRT capture objects (free-threaded frame pool, its session)
// and the WinRT Direct3D device are agile: usable from any thread.
unsafe impl Send for Opened {}

/// Opens a live capture of `hwnd` on the calling thread (meant for a worker
/// thread; needs a COM apartment, see `open_on_worker`).
pub fn open(device: IDirect3DDevice, hwnd: isize) -> Result<Opened> {
    let interop = windows_core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(HWND(hwnd as *mut _))? };
    let size = item.Size()?;
    if size.Width <= 0 || size.Height <= 0 {
        return Err(windows_core::Error::empty());
    }
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
        &device,
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        FRAME_POOL_BUFFERS,
        size,
    )?;
    let session = pool.CreateCaptureSession(&item)?;
    let _ = session.SetIsCursorCaptureEnabled(false);
    let _ = session.SetIsBorderRequired(false);
    session.StartCapture()?;
    Ok(Opened {
        hwnd,
        pool,
        session,
        device,
        size,
        handed_over: false,
    })
}

/// Opens a live capture of `hwnd` on a short-lived worker thread; the answer
/// arrives on the returned channel. The UI thread only waits for it with
/// `try_recv`, never blocks.
pub fn open_on_worker(gfx: &Gfx, hwnd: isize) -> Result<std::sync::mpsc::Receiver<Result<Opened>>> {
    struct SendDevice(IDirect3DDevice);
    // SAFETY: the WinRT Direct3D device is agile.
    unsafe impl Send for SendDevice {}
    let device = SendDevice(gfx.d3d_device()?);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("azr-capture-open".into())
        .spawn(move || {
            let device = device;
            unsafe {
                let _ = windows::Win32::System::WinRT::RoInitialize(
                    windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
                );
            }
            let _ = tx.send(open(device.0, hwnd));
        })
        .map_err(|_| windows_core::Error::empty())?;
    Ok(rx)
}

impl Opened {
    /// UI thread: adds the drawing surface the frames are copied into.
    pub fn finish(mut self, gfx: &Gfx) -> Result<Capture> {
        let surface = gfx.new_surface(self.size.Width as u32, self.size.Height as u32)?;
        self.handed_over = true;
        Ok(Capture {
            hwnd: self.hwnd,
            pool: self.pool.clone(),
            session: self.session.clone(),
            device: self.device.clone(),
            size: self.size,
            surface,
            has_frame: false,
            patch: None,
            frame_count: 0,
            last_frame_at: None,
        })
    }
}

impl Capture {
    /// Opens a capture on the calling thread (blocks ~100 ms: prefer
    /// `open_on_worker` from the UI thread).
    pub fn start(gfx: &Gfx, hwnd: isize) -> Result<Capture> {
        open(gfx.d3d_device()?, hwnd)?.finish(gfx)
    }

    pub fn size(&self) -> (i32, i32) {
        (self.size.Width, self.size.Height)
    }

    pub fn hwnd(&self) -> isize {
        self.hwnd
    }

    pub fn frame_health(&self) -> (u64, Option<u128>) {
        (
            self.frame_count,
            self.last_frame_at.map(|at| at.elapsed().as_millis()),
        )
    }

    pub fn poll(&mut self, gfx: &Gfx) -> bool {
        let mut last = None;
        while let Ok(f) = self.pool.TryGetNextFrame() {
            last = Some(f);
        }
        let Some(frame) = last else { return false };
        let Ok(cs) = frame.ContentSize() else {
            return false;
        };
        if cs.Width <= 0 || cs.Height <= 0 {
            return false;
        }
        if cs.Width != self.size.Width || cs.Height != self.size.Height {
            let _ = self.pool.Recreate(
                &self.device,
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                FRAME_POOL_BUFFERS,
                cs,
            );
            self.size = cs;
        }
        let copied = (|| -> Result<bool> {
            let surf = frame.Surface()?;
            let access: IDirect3DDxgiInterfaceAccess = surf.cast()?;
            let tex: ID3D11Texture2D = unsafe { access.GetInterface()? };
            let (w, h) = (cs.Width as u32, cs.Height as u32);
            gfx.copy_into(&self.surface, &tex, w, h, self.patch.as_ref())?;
            Ok(true)
        })()
        .unwrap_or(false);
        let _ = frame.Close();
        if copied {
            self.has_frame = true;
            self.frame_count = self.frame_count.saturating_add(1);
            self.last_frame_at = Some(Instant::now());
        }
        copied
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        close_later(&self.session, &self.pool, &self.device);
    }
}
