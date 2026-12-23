//! Native Windows Clipboard adapter supporting instant image paste (`CF_DIB` + `PNG` for
//! Zalo/Discord/Slack/Telegram/Chrome/Photoshop), UTF-16 text, and file drops (`CF_HDROP`).

use std::path::PathBuf;
use std::time::Duration;

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::capture::ClipboardPort;
use skyfsnap_domain::image::PixelBuffer;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, POINT};
use windows::Win32::Graphics::Gdi::{BITMAPINFOHEADER, BI_RGB};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Ole::{CF_DIB, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::DROPFILES;

use crate::encode_wide;

#[derive(Default)]
pub struct Win32ClipboardAdapter;

impl Win32ClipboardAdapter {
    pub fn new() -> Self {
        Self
    }

    /// Helper primarily used by OS contract tests to verify text round-trip.
    pub fn read_text(&self) -> AppResult<Option<String>> {
        let _guard = open_clipboard_with_retry()?;
        // SAFETY: Clipboard is open on the current thread.
        let Ok(handle) = (unsafe { GetClipboardData(u32::from(CF_UNICODETEXT.0)) }) else {
            return Ok(None);
        };
        let hglobal = HGLOBAL(handle.0);
        // SAFETY: Locks global memory block owned by clipboard while clipboard remains open.
        let ptr = unsafe { GlobalLock(hglobal) }.cast::<u16>();
        if ptr.is_null() {
            return Ok(None);
        }
        let mut len = 0usize;
        // SAFETY: `CF_UNICODETEXT` is NUL-terminated UTF-16.
        while unsafe { *ptr.add(len) } != 0 {
            len += 1;
        }
        let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
        let text = String::from_utf16_lossy(slice);
        // SAFETY: Balances `GlobalLock`.
        let _ = unsafe { GlobalUnlock(hglobal) };
        Ok(Some(text))
    }
}

impl ClipboardPort for Win32ClipboardAdapter {
    fn write_image(&self, image: &PixelBuffer, png_bytes: Option<&[u8]>) -> AppResult<()> {
        let _guard = open_clipboard_with_retry()?;
        // SAFETY: Clipboard is owned by this thread via `_guard`.
        unsafe { EmptyClipboard() }
            .map_err(|e| ApplicationError::Clipboard(format!("EmptyClipboard failed: {e}")))?;

        // 1. Write standard CF_DIB (32-bit bottom-up BGRA) accepted by every Windows app.
        let dib = build_cf_dib_payload(image);
        set_clipboard_bytes(u32::from(CF_DIB.0), &dib)?;

        // 2. Also write registered "PNG" format so Discord/Zalo/Slack/Figma get lossless PNG.
        if let Some(png) = png_bytes {
            let fmt_name = encode_wide("PNG");
            // SAFETY: Registers or fetches the standard Windows "PNG" clipboard format ID.
            let png_fmt = unsafe { RegisterClipboardFormatW(PCWSTR(fmt_name.as_ptr())) };
            if png_fmt != 0 {
                set_clipboard_bytes(png_fmt, png)?;
            }
        }

        Ok(())
    }

    fn read_image(&self) -> AppResult<Option<PixelBuffer>> {
        let _guard = open_clipboard_with_retry()?;
        // SAFETY: Clipboard is open on the current thread.
        let Ok(handle) = (unsafe { GetClipboardData(u32::from(CF_DIB.0)) }) else {
            return Ok(None);
        };
        let hglobal = HGLOBAL(handle.0);
        // SAFETY: Inspects size and locks clipboard-owned HGLOBAL while clipboard remains open.
        let total_size = unsafe { GlobalSize(hglobal) };
        if total_size < std::mem::size_of::<BITMAPINFOHEADER>() {
            return Ok(None);
        }
        let ptr = unsafe { GlobalLock(hglobal) }.cast::<u8>();
        if ptr.is_null() {
            return Ok(None);
        }
        // SAFETY: `total_size` bytes are valid for the lifetime of the lock.
        let bytes = unsafe { std::slice::from_raw_parts(ptr, total_size) };
        let parsed = parse_cf_dib_payload(bytes);
        // SAFETY: Balances `GlobalLock`.
        let _ = unsafe { GlobalUnlock(hglobal) };
        Ok(parsed)
    }

    fn write_text(&self, text: &str) -> AppResult<()> {
        let _guard = open_clipboard_with_retry()?;
        // SAFETY: Clipboard is owned by this thread via `_guard`.
        unsafe { EmptyClipboard() }
            .map_err(|e| ApplicationError::Clipboard(format!("EmptyClipboard failed: {e}")))?;

        let wide = encode_wide(text);
        // SAFETY: Viewing UTF-16 slice as raw bytes for clipboard allocation.
        let bytes = unsafe {
            std::slice::from_raw_parts(
                wide.as_ptr().cast::<u8>(),
                wide.len() * std::mem::size_of::<u16>(),
            )
        };
        set_clipboard_bytes(u32::from(CF_UNICODETEXT.0), bytes)
    }

    fn write_file_paths(&self, paths: &[PathBuf]) -> AppResult<()> {
        if paths.is_empty() {
            return Ok(());
        }
        let _guard = open_clipboard_with_retry()?;
        // SAFETY: Clipboard is owned by this thread via `_guard`.
        unsafe { EmptyClipboard() }
            .map_err(|e| ApplicationError::Clipboard(format!("EmptyClipboard failed: {e}")))?;

        let header = DROPFILES {
            pFiles: std::mem::size_of::<DROPFILES>() as u32,
            pt: POINT::default(),
            fNC: false.into(),
            fWide: true.into(),
        };

        let mut wide_list: Vec<u16> = Vec::new();
        for p in paths {
            wide_list.extend(p.to_string_lossy().encode_utf16());
            wide_list.push(0);
        }
        wide_list.push(0); // Double-NUL terminator required by CF_HDROP

        let header_size = std::mem::size_of::<DROPFILES>();
        let list_bytes = wide_list.len() * std::mem::size_of::<u16>();
        let mut payload = vec![0u8; header_size + list_bytes];

        // SAFETY: Copies `DROPFILES` struct header and UTF-16 path list into contiguous payload.
        unsafe {
            std::ptr::copy_nonoverlapping(
                (&header as *const DROPFILES).cast::<u8>(),
                payload.as_mut_ptr(),
                header_size,
            );
            std::ptr::copy_nonoverlapping(
                wide_list.as_ptr().cast::<u8>(),
                payload.as_mut_ptr().add(header_size),
                list_bytes,
            );
        }

        set_clipboard_bytes(u32::from(CF_HDROP.0), &payload)
    }
}

fn build_cf_dib_payload(image: &PixelBuffer) -> Vec<u8> {
    let w = image.width();
    let h = image.height();
    let row_bytes = (w as usize) * 4;
    let pixel_bytes = row_bytes * (h as usize);
    let header_size = std::mem::size_of::<BITMAPINFOHEADER>();

    let header = BITMAPINFOHEADER {
        biSize: header_size as u32,
        biWidth: w as i32,
        biHeight: h as i32, // Positive height = bottom-up DIB (maximizes compatibility across apps)
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        biSizeImage: pixel_bytes as u32,
        ..Default::default()
    };

    let mut out = vec![0u8; header_size + pixel_bytes];
    // SAFETY: Serializes plain-old-data `BITMAPINFOHEADER` into payload start.
    unsafe {
        std::ptr::copy_nonoverlapping(
            (&header as *const BITMAPINFOHEADER).cast::<u8>(),
            out.as_mut_ptr(),
            header_size,
        );
    }

    let src = image.bgra_bytes();
    let src_stride = image.stride() as usize;
    for y in 0..h as usize {
        let src_y = (h as usize - 1) - y;
        let src_start = src_y * src_stride;
        let dst_start = header_size + y * row_bytes;
        out[dst_start..dst_start + row_bytes]
            .copy_from_slice(&src[src_start..src_start + row_bytes]);
    }
    out
}

fn parse_cf_dib_payload(bytes: &[u8]) -> Option<PixelBuffer> {
    let min_hdr = std::mem::size_of::<BITMAPINFOHEADER>();
    if bytes.len() < min_hdr {
        return None;
    }
    let mut header = BITMAPINFOHEADER::default();
    // SAFETY: Copies plain-old-data `BITMAPINFOHEADER` bytes from validated slice.
    unsafe {
        std::ptr::copy_nonoverlapping(
            bytes.as_ptr(),
            (&mut header as *mut BITMAPINFOHEADER).cast::<u8>(),
            min_hdr,
        );
    }
    let w = u32::try_from(header.biWidth).ok()?;
    let h = header.biHeight.unsigned_abs();
    if w == 0 || h == 0 || w > 16_384 || h > 16_384 {
        return None;
    }
    let bottom_up = header.biHeight > 0;
    let bpp = header.biBitCount;
    if bpp != 32 && bpp != 24 {
        return None;
    }

    let hdr_size = (header.biSize as usize).max(min_hdr);
    // BI_BITFIELDS (3) adds 12 bytes of channel masks right after BITMAPINFOHEADER (size 40).
    let mask_extra = if header.biCompression == 3 && header.biSize == 40 {
        12
    } else {
        0
    };
    let palette_bytes = (header.biClrUsed as usize) * 4;
    let pixel_offset = hdr_size
        .checked_add(mask_extra)?
        .checked_add(palette_bytes)?;

    let src_row_bytes = (((w as usize) * usize::from(bpp)).div_ceil(32)) * 4;
    let required = pixel_offset.checked_add(src_row_bytes.checked_mul(h as usize)?)?;
    if bytes.len() < required {
        return None;
    }

    let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
    for y in 0..h as usize {
        let src_y = if bottom_up { (h as usize - 1) - y } else { y };
        let src_row = &bytes[pixel_offset + src_y * src_row_bytes..];
        let dst_row = &mut bgra[y * (w as usize) * 4..(y + 1) * (w as usize) * 4];
        if bpp == 32 {
            dst_row.copy_from_slice(&src_row[..(w as usize) * 4]);
            // Ensure alpha is opaque if all alpha bytes are zero (common in GDI/PrintScreen DIBs).
            if dst_row.as_chunks::<4>().0.iter().all(|px| px[3] == 0) {
                for px in dst_row.as_chunks_mut::<4>().0 {
                    px[3] = 255;
                }
            }
        } else {
            for x in 0..w as usize {
                dst_row[x * 4] = src_row[x * 3];
                dst_row[x * 4 + 1] = src_row[x * 3 + 1];
                dst_row[x * 4 + 2] = src_row[x * 3 + 2];
                dst_row[x * 4 + 3] = 255;
            }
        }
    }
    PixelBuffer::from_bgra(w, h, w * 4, bgra).ok()
}

fn set_clipboard_bytes(format: u32, data: &[u8]) -> AppResult<()> {
    // SAFETY: Allocates movable HGLOBAL, copies data, unlocks, and transfers ownership to Windows
    // clipboard on success.
    unsafe {
        let hmem = GlobalAlloc(GMEM_MOVEABLE, data.len())
            .map_err(|e| ApplicationError::Clipboard(format!("GlobalAlloc failed: {e}")))?;
        let ptr = GlobalLock(hmem).cast::<u8>();
        if ptr.is_null() {
            return Err(ApplicationError::Clipboard(
                "GlobalLock returned null".to_string(),
            ));
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
        let _ = GlobalUnlock(hmem);

        SetClipboardData(format, HANDLE(hmem.0))
            .map_err(|e| ApplicationError::Clipboard(format!("SetClipboardData failed: {e}")))?;
        Ok(())
    }
}

struct ClipboardGuard;
impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        // SAFETY: Balances `OpenClipboard`.
        let _ = unsafe { CloseClipboard() };
    }
}

fn open_clipboard_with_retry() -> AppResult<ClipboardGuard> {
    for _ in 0..6 {
        // SAFETY: Opens clipboard for current process; retries briefly if another app holds it.
        if unsafe { OpenClipboard(HWND::default()) }.is_ok() {
            return Ok(ClipboardGuard);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Err(ApplicationError::Clipboard(
        "OpenClipboard failed after retries (clipboard busy)".to_string(),
    ))
}
