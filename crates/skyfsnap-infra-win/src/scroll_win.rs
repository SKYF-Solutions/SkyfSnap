//! Native Windows Automated Vertical Scroll Capturer (`Win32ScrollCapturer`).
//!
//! Moves the cursor to the center of the selected region, captures sequential frames via fast
//! DWM-backed `BitBlt`, sends smooth mouse wheel scrolls via `SendInput`, stops automatically
//! when content reaches the bottom (2 identical frames) or immediately when the user presses `Esc`.

use std::time::Duration;

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::utilities::ScrollCapturePort;
use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::image::PixelBuffer;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_WHEEL, MOUSEINPUT,
    VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::SetCursorPos;

#[derive(Default)]
pub struct Win32ScrollCapturer;

impl Win32ScrollCapturer {
    pub fn new() -> Self {
        Self
    }
}

impl ScrollCapturePort for Win32ScrollCapturer {
    fn capture_scroll_frames(
        &self,
        region: Rect,
        max_frames: usize,
    ) -> AppResult<Vec<PixelBuffer>> {
        if region.is_empty() {
            return Ok(Vec::new());
        }

        // Brief settle after overlay closes so target window regains focus cleanly.
        std::thread::sleep(Duration::from_millis(140));

        let cx = region.x + (region.width as i32) / 2;
        let cy = region.y + (region.height as i32) / 2;
        // SAFETY: Moves mouse cursor into the selected scroll viewport so wheel events scroll it.
        let _ = unsafe { SetCursorPos(cx, cy) };
        std::thread::sleep(Duration::from_millis(60));

        let mut frames = Vec::with_capacity(max_frames.min(24));
        let first = capture_region_gdi(region)?;
        let mut last_hash = quick_frame_hash(&first);
        frames.push(first);

        let mut unchanged_streak = 0u8;
        for _ in 1..max_frames {
            // Stop immediately if user presses Escape.
            if (unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) } & (1 << 15)) != 0 {
                break;
            }

            send_wheel_scroll(-360); // 3 standard wheel notches downward
            std::thread::sleep(Duration::from_millis(210));

            let frame = capture_region_gdi(region)?;
            let h = quick_frame_hash(&frame);
            if h == last_hash {
                unchanged_streak += 1;
                if unchanged_streak >= 2 {
                    break;
                }
            } else {
                unchanged_streak = 0;
                last_hash = h;
                frames.push(frame);
            }
        }

        Ok(frames)
    }
}

fn send_wheel_scroll(delta: i32) {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: delta as u32,
                dwFlags: MOUSEEVENTF_WHEEL,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    // SAFETY: Sends a single standard vertical wheel event to the window under the cursor.
    let _ = unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
}

fn capture_region_gdi(region: Rect) -> AppResult<PixelBuffer> {
    let w = region.width;
    let h = region.height;
    let err = |msg: &str| ApplicationError::Capture(format!("scroll BitBlt: {msg}"));

    unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            return Err(err("GetDC failed"));
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_invalid() {
            let _ = ReleaseDC(None, screen_dc);
            return Err(err("CreateCompatibleDC failed"));
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32), // Top-down BGRA
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
        let Ok(hbm) = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0) else {
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
            return Err(err("CreateDIBSection failed"));
        };
        if bits_ptr.is_null() {
            let _ = DeleteObject(hbm);
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(None, screen_dc);
            return Err(err("CreateDIBSection null bits"));
        }

        let old = SelectObject(mem_dc, hbm);
        let blt_ok = BitBlt(
            mem_dc, 0, 0, w as i32, h as i32, screen_dc, region.x, region.y, SRCCOPY,
        )
        .is_ok();

        let len = (w as usize) * (h as usize) * 4;
        let mut bgra = vec![0u8; len];
        if blt_ok {
            std::ptr::copy_nonoverlapping(bits_ptr.cast::<u8>(), bgra.as_mut_ptr(), len);
            for px in bgra.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
        }

        SelectObject(mem_dc, old);
        let _ = DeleteObject(hbm);
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);

        if !blt_ok {
            return Err(err("BitBlt failed"));
        }
        PixelBuffer::from_bgra(w, h, w * 4, bgra)
            .map_err(|e| ApplicationError::Capture(format!("scroll buffer: {e}")))
    }
}

fn quick_frame_hash(frame: &PixelBuffer) -> u64 {
    let bytes = frame.bgra_bytes();
    let step = (bytes.len() / 2048).max(4) & !3;
    let mut hash: u64 = 0xcbf29ce484222325;
    let mut i = 0usize;
    while i + 3 < bytes.len() {
        let px = u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], 0]);
        hash ^= u64::from(px);
        hash = hash.wrapping_mul(0x100000001b3);
        i += step.max(4);
    }
    hash
}
