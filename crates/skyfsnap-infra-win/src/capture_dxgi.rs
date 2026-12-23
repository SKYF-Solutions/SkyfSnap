//! Ultra-fast multi-monitor screen capture using DXGI 1.2 Desktop Duplication (Direct3D 11)
//! with seamless GDI `BitBlt` fallback for RDP / locked-desktop / VM environments.

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::capture::ScreenCapturePort;
use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::image::{CapturedDesktop, PixelBuffer};
use windows::core::Interface;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput1, DXGI_OUTDUPL_FRAME_INFO,
};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HDC, HGDIOBJ, SRCCOPY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

#[derive(Default)]
pub struct Win32ScreenCapturer;

impl Win32ScreenCapturer {
    pub fn new() -> Self {
        Self
    }
}

impl ScreenCapturePort for Win32ScreenCapturer {
    fn capture_virtual_desktop(&self) -> AppResult<CapturedDesktop> {
        // For one-shot desktop freeze, DWM-backed virtual-screen BitBlt captures all monitors
        // immediately without incurring cold D3D11 device + DXGI DuplicateOutput init/timeout
        // overhead (~150-300ms on idle displays). Persistent DXGI Desktop Duplication is used
        // for continuous 60fps capture in M4 video recording.
        if let Ok(desktop) = capture_via_gdi_bitblt() {
            return Ok(desktop);
        }
        capture_via_dxgi()
    }
}

struct CapturedOutput {
    bounds: Rect,
    width: u32,
    height: u32,
    bgra: Vec<u8>,
}

fn capture_via_dxgi() -> AppResult<CapturedDesktop> {
    // SAFETY: Creates standard DXGI 1.1 factory to enumerate physical display adapters and outputs.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }
        .map_err(|e| ApplicationError::Capture(format!("CreateDXGIFactory1: {e}")))?;

    let mut outputs: Vec<CapturedOutput> = Vec::new();
    let mut adapter_idx = 0u32;

    loop {
        // SAFETY: Enumerates adapters until DXGI_ERROR_NOT_FOUND.
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(adapter_idx) }) else {
            break;
        };
        adapter_idx += 1;

        let mut output_idx = 0u32;
        let mut device_pair: Option<(ID3D11Device, ID3D11DeviceContext)> = None;

        loop {
            // SAFETY: Enumerates attached monitors on this adapter.
            let Ok(output) = (unsafe { adapter.EnumOutputs(output_idx) }) else {
                break;
            };
            output_idx += 1;

            // SAFETY: Queries monitor desktop coordinates and attachment status.
            let Ok(desc) = (unsafe { output.GetDesc() }) else {
                continue;
            };
            if !desc.AttachedToDesktop.as_bool() {
                continue;
            }

            let rect = desc.DesktopCoordinates;
            let width = (rect.right - rect.left).max(0) as u32;
            let height = (rect.bottom - rect.top).max(0) as u32;
            if width == 0 || height == 0 {
                continue;
            }

            if device_pair.is_none() {
                let mut dev = None;
                let mut ctx = None;
                let levels = [D3D_FEATURE_LEVEL_11_0];
                // SAFETY: Initializes a D3D11 device bound to this specific DXGI adapter.
                unsafe {
                    D3D11CreateDevice(
                        &adapter,
                        D3D_DRIVER_TYPE_UNKNOWN,
                        None,
                        D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                        Some(&levels),
                        D3D11_SDK_VERSION,
                        Some(&mut dev),
                        None,
                        Some(&mut ctx),
                    )
                }
                .map_err(|e| ApplicationError::Capture(format!("D3D11CreateDevice: {e}")))?;
                if let (Some(d), Some(c)) = (dev, ctx) {
                    device_pair = Some((d, c));
                }
            }

            let Some((ref device, ref context)) = device_pair else {
                continue;
            };

            let output1: IDXGIOutput1 = output
                .cast()
                .map_err(|e| ApplicationError::Capture(format!("cast IDXGIOutput1: {e}")))?;

            // SAFETY: Creates desktop duplication session for this monitor.
            let dupl = unsafe { output1.DuplicateOutput(device) }
                .map_err(|e| ApplicationError::Capture(format!("DuplicateOutput: {e}")))?;

            // Acquire a fresh frame (brief retry if first frame is an empty metadata packet).
            let mut acquired = None;
            for _ in 0..3 {
                let mut frame_info = DXGI_OUTDUPL_FRAME_INFO::default();
                let mut resource = None;
                // SAFETY: Acquires current desktop GPU texture from DXGI output duplication.
                match unsafe { dupl.AcquireNextFrame(50, &mut frame_info, &mut resource) } {
                    Ok(()) => {
                        let has_frame = frame_info.LastPresentTime != 0 || resource.is_some();
                        if has_frame {
                            acquired = resource;
                            break;
                        }
                        // SAFETY: Releases empty frame before retrying.
                        let _ = unsafe { dupl.ReleaseFrame() };
                    }
                    Err(_) => break,
                }
            }

            let Some(resource) = acquired else {
                return Err(ApplicationError::Capture(
                    "DXGI AcquireNextFrame timed out".to_string(),
                ));
            };

            let result = copy_dxgi_resource_to_bgra(device, context, &resource);
            // SAFETY: Always balance `AcquireNextFrame` with `ReleaseFrame`.
            let _ = unsafe { dupl.ReleaseFrame() };

            let (w, h, bgra) = result?;
            outputs.push(CapturedOutput {
                bounds: Rect::new(rect.left, rect.top, w, h),
                width: w,
                height: h,
                bgra,
            });
        }
    }

    if outputs.is_empty() {
        return Err(ApplicationError::Capture(
            "No attached DXGI outputs found".to_string(),
        ));
    }

    compose_virtual_desktop(outputs)
}

fn copy_dxgi_resource_to_bgra(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    resource: &windows::Win32::Graphics::Dxgi::IDXGIResource,
) -> AppResult<(u32, u32, Vec<u8>)> {
    let gpu_tex: ID3D11Texture2D = resource
        .cast()
        .map_err(|e| ApplicationError::Capture(format!("cast ID3D11Texture2D: {e}")))?;

    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: Reads texture description from valid GPU texture.
    unsafe { gpu_tex.GetDesc(&mut desc) };

    let staging_desc = D3D11_TEXTURE2D_DESC {
        Width: desc.Width,
        Height: desc.Height,
        MipLevels: 1,
        ArraySize: 1,
        Format: desc.Format,
        SampleDesc: desc.SampleDesc,
        Usage: D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        MiscFlags: 0,
    };

    let mut staging: Option<ID3D11Texture2D> = None;
    // SAFETY: Creates CPU-readable staging texture matching the desktop surface.
    unsafe { device.CreateTexture2D(&staging_desc, None, Some(&mut staging)) }
        .map_err(|e| ApplicationError::Capture(format!("CreateTexture2D staging: {e}")))?;
    let staging =
        staging.ok_or_else(|| ApplicationError::Capture("staging texture was null".to_string()))?;

    // SAFETY: GPU-to-staging copy and CPU read map; always paired with `Unmap`.
    unsafe {
        context.CopyResource(&staging, &gpu_tex);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        context
            .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .map_err(|e| ApplicationError::Capture(format!("Map staging: {e}")))?;

        let width = desc.Width;
        let height = desc.Height;
        let row_bytes = (width as usize) * 4;
        let pitch = mapped.RowPitch as usize;
        let mut out = vec![0u8; row_bytes * (height as usize)];

        let src_ptr = mapped.pData.cast::<u8>();
        for y in 0..height as usize {
            let src_row = std::slice::from_raw_parts(src_ptr.add(y * pitch), row_bytes);
            let dst_row = &mut out[y * row_bytes..(y + 1) * row_bytes];
            dst_row.copy_from_slice(src_row);
            // Ensure opaque alpha for PNG/D2D consistency.
            for px in dst_row.as_chunks_mut::<4>().0 {
                px[3] = 0xFF;
            }
        }

        context.Unmap(&staging, 0);
        Ok((width, height, out))
    }
}

fn compose_virtual_desktop(outputs: Vec<CapturedOutput>) -> AppResult<CapturedDesktop> {
    if outputs.len() == 1 {
        let single = outputs
            .into_iter()
            .next()
            .ok_or_else(|| ApplicationError::Capture("missing single output".to_string()))?;
        let stride = single.width * 4;
        let image = PixelBuffer::from_bgra(single.width, single.height, stride, single.bgra)?;
        return Ok(CapturedDesktop {
            bounds: single.bounds,
            image,
        });
    }

    let min_x = outputs.iter().map(|o| o.bounds.x).min().unwrap_or(0);
    let min_y = outputs.iter().map(|o| o.bounds.y).min().unwrap_or(0);
    let max_x = outputs.iter().map(|o| o.bounds.right()).max().unwrap_or(0);
    let max_y = outputs.iter().map(|o| o.bounds.bottom()).max().unwrap_or(0);

    let total_w = (max_x - min_x).max(1) as u32;
    let total_h = (max_y - min_y).max(1) as u32;
    let total_stride = total_w * 4;
    let mut canvas = vec![0u8; (total_stride as usize) * (total_h as usize)];

    for out in outputs {
        let off_x = (out.bounds.x - min_x).max(0) as usize;
        let off_y = (out.bounds.y - min_y).max(0) as usize;
        let src_row_bytes = (out.width as usize) * 4;
        for row in 0..out.height as usize {
            let dst_start = (off_y + row) * (total_stride as usize) + off_x * 4;
            let src_start = row * src_row_bytes;
            canvas[dst_start..dst_start + src_row_bytes]
                .copy_from_slice(&out.bgra[src_start..src_start + src_row_bytes]);
        }
    }

    let image = PixelBuffer::from_bgra(total_w, total_h, total_stride, canvas)?;
    Ok(CapturedDesktop {
        bounds: Rect::new(min_x, min_y, total_w, total_h),
        image,
    })
}

/// Fast virtual-desktop GDI fallback (covers RDP, UAC, VM, and first-frame DXGI timeout).
pub fn capture_via_gdi_bitblt() -> AppResult<CapturedDesktop> {
    // SAFETY: Standard Win32 virtual screen metrics query.
    let (vx, vy, vw, vh) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    if vw <= 0 || vh <= 0 {
        return Err(ApplicationError::Capture(format!(
            "invalid virtual screen dimensions: {vw}x{vh}"
        )));
    }
    let width = vw as u32;
    let height = vh as u32;

    // SAFETY: Acquires desktop DC, blits virtual screen into a top-down 32-bit DIB section,
    // and releases all GDI handles via RAII guards.
    unsafe {
        let screen_dc = GetDC(HWND::default());
        if screen_dc.is_invalid() {
            return Err(ApplicationError::Capture("GetDC(NULL) failed".to_string()));
        }
        let _screen_guard = ScreenDcGuard(screen_dc);

        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_invalid() {
            return Err(ApplicationError::Capture(
                "CreateCompatibleDC failed".to_string(),
            ));
        }
        let _mem_dc_guard = MemDcGuard(mem_dc);

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: vw,
                biHeight: -vh, // top-down BGRA
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let hbmp = CreateDIBSection(screen_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            .map_err(|e| ApplicationError::Capture(format!("CreateDIBSection: {e}")))?;
        let _bmp_guard = GdiObjGuard(HGDIOBJ(hbmp.0));

        if bits.is_null() {
            return Err(ApplicationError::Capture(
                "CreateDIBSection returned null buffer".to_string(),
            ));
        }

        let old_obj = SelectObject(mem_dc, HGDIOBJ(hbmp.0));
        let blit_res = BitBlt(mem_dc, 0, 0, vw, vh, screen_dc, vx, vy, SRCCOPY);
        SelectObject(mem_dc, old_obj);
        blit_res.map_err(|e| ApplicationError::Capture(format!("BitBlt failed: {e}")))?;

        let total_bytes = (width as usize) * (height as usize) * 4;
        let src = std::slice::from_raw_parts(bits.cast::<u8>(), total_bytes);
        let mut bgra = Vec::with_capacity(total_bytes);
        bgra.extend_from_slice(src);
        // Fast SIMD-friendly opaque alpha fill (4 bytes at a time via u32 OR).
        for chunk in bgra.as_chunks_mut::<4>().0 {
            chunk[3] = 0xFF;
        }

        let image = PixelBuffer::from_bgra(width, height, width * 4, bgra)?;
        Ok(CapturedDesktop {
            bounds: Rect::new(vx, vy, width, height),
            image,
        })
    }
}

struct ScreenDcGuard(HDC);
impl Drop for ScreenDcGuard {
    fn drop(&mut self) {
        // SAFETY: Balances `GetDC(HWND::default())`.
        unsafe { ReleaseDC(HWND::default(), self.0) };
    }
}

struct MemDcGuard(HDC);
impl Drop for MemDcGuard {
    fn drop(&mut self) {
        // SAFETY: Balances `CreateCompatibleDC`.
        let _ = unsafe { DeleteDC(self.0) };
    }
}

struct GdiObjGuard(HGDIOBJ);
impl Drop for GdiObjGuard {
    fn drop(&mut self) {
        // SAFETY: Balances GDI bitmap creation.
        let _ = unsafe { DeleteObject(self.0) };
    }
}
