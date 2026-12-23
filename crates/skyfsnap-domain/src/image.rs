//! Raw pixel buffer & capture domain entities (zero external dependencies).

use crate::color::ColorRgba;
use crate::error::DomainError;
use crate::geometry::Rect;

/// Uncompressed 32-bit BGRA8 pixel buffer matching native DXGI / Direct2D / CoreGraphics layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PixelBuffer {
    width: u32,
    height: u32,
    /// Stride in bytes (`>= width * 4`).
    stride: u32,
    /// Raw BGRA8 pixel data (`B, G, R, A` byte order per pixel).
    bgra: Vec<u8>,
}

impl PixelBuffer {
    pub fn from_bgra(
        width: u32,
        height: u32,
        stride: u32,
        bgra: Vec<u8>,
    ) -> Result<Self, DomainError> {
        let min_stride = width
            .checked_mul(4)
            .ok_or(DomainError::InvalidImageDimensions { width, height })?;
        if width == 0 || height == 0 || stride < min_stride {
            return Err(DomainError::InvalidImageDimensions { width, height });
        }
        let required = (stride as usize)
            .checked_mul(height as usize)
            .ok_or(DomainError::InvalidImageDimensions { width, height })?;
        if bgra.len() < required {
            return Err(DomainError::InvalidPixelBufferLength {
                expected: required,
                actual: bgra.len(),
            });
        }
        Ok(Self {
            width,
            height,
            stride,
            bgra,
        })
    }

    pub fn new_solid(width: u32, height: u32, color: ColorRgba) -> Result<Self, DomainError> {
        let stride = width
            .checked_mul(4)
            .ok_or(DomainError::InvalidImageDimensions { width, height })?;
        if width == 0 || height == 0 {
            return Err(DomainError::InvalidImageDimensions { width, height });
        }
        let mut bgra = Vec::with_capacity((stride as usize) * (height as usize));
        for _ in 0..(width as usize * height as usize) {
            bgra.push(color.b);
            bgra.push(color.g);
            bgra.push(color.r);
            bgra.push(color.a);
        }
        Ok(Self {
            width,
            height,
            stride,
            bgra,
        })
    }

    pub const fn width(&self) -> u32 {
        self.width
    }

    pub const fn height(&self) -> u32 {
        self.height
    }

    pub const fn stride(&self) -> u32 {
        self.stride
    }

    pub fn bgra_bytes(&self) -> &[u8] {
        &self.bgra
    }

    /// Inspect the pixel color at `(x, y)` in buffer-local coordinates.
    pub fn pixel_at(&self, x: u32, y: u32) -> Option<ColorRgba> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let offset = (y as usize) * (self.stride as usize) + (x as usize) * 4;
        Some(ColorRgba::new(
            self.bgra[offset + 2],
            self.bgra[offset + 1],
            self.bgra[offset],
            self.bgra[offset + 3],
        ))
    }

    /// Crop a sub-rectangle expressed in buffer-local coordinates (`0..width`, `0..height`).
    pub fn crop(&self, region: Rect) -> Result<Self, DomainError> {
        let full = Rect::new(0, 0, self.width, self.height);
        let clamped = region
            .intersect(full)
            .ok_or(DomainError::EmptyCaptureRegion)?;
        if clamped.is_empty() {
            return Err(DomainError::EmptyCaptureRegion);
        }

        let out_stride = clamped.width * 4;
        let mut out = vec![0u8; (out_stride as usize) * (clamped.height as usize)];
        for row in 0..clamped.height {
            let src_y = (clamped.y as u32 + row) as usize;
            let src_start = src_y * (self.stride as usize) + (clamped.x as usize) * 4;
            let src_end = src_start + (out_stride as usize);
            let dst_start = (row as usize) * (out_stride as usize);
            let dst_end = dst_start + (out_stride as usize);
            out[dst_start..dst_end].copy_from_slice(&self.bgra[src_start..src_end]);
        }

        Self::from_bgra(clamped.width, clamped.height, out_stride, out)
    }

    /// Convert tightly packed RGBA8 bytes (needed by PNG/WebP encoders).
    pub fn to_rgba_tight(&self) -> Vec<u8> {
        let row_bytes = (self.width as usize) * 4;
        let mut rgba = Vec::with_capacity(row_bytes * (self.height as usize));
        for y in 0..self.height as usize {
            let row_start = y * (self.stride as usize);
            let row = &self.bgra[row_start..row_start + row_bytes];
            for px in row.as_chunks::<4>().0 {
                rgba.push(px[2]); // R
                rgba.push(px[1]); // G
                rgba.push(px[0]); // B
                rgba.push(px[3]); // A
            }
        }
        rgba
    }

    /// Convert tightly packed RGB8 bytes (needed by JPEG encoder).
    pub fn to_rgb_tight(&self) -> Vec<u8> {
        let row_bytes = (self.width as usize) * 4;
        let mut rgb = Vec::with_capacity((self.width as usize) * (self.height as usize) * 3);
        for y in 0..self.height as usize {
            let row_start = y * (self.stride as usize);
            let row = &self.bgra[row_start..row_start + row_bytes];
            for px in row.as_chunks::<4>().0 {
                rgb.push(px[2]); // R
                rgb.push(px[1]); // G
                rgb.push(px[0]); // B
            }
        }
        rgb
    }
}

/// Snapshot of the entire virtual desktop (spanning all monitors, including negative offsets).
#[derive(Debug, Clone)]
pub struct CapturedDesktop {
    pub bounds: Rect,
    pub image: PixelBuffer,
}

impl CapturedDesktop {
    /// Crop a rectangle in virtual-desktop screen coordinates into a standalone `PixelBuffer`.
    pub fn crop_screen_rect(&self, screen_rect: Rect) -> Result<PixelBuffer, DomainError> {
        let local = Rect::new(
            screen_rect.x - self.bounds.x,
            screen_rect.y - self.bounds.y,
            screen_rect.width,
            screen_rect.height,
        );
        self.image.crop(local)
    }

    /// Read pixel color at virtual-desktop screen coordinates.
    pub fn pixel_at_screen(&self, screen_x: i32, screen_y: i32) -> Option<ColorRgba> {
        let lx = screen_x - self.bounds.x;
        let ly = screen_y - self.bounds.y;
        if lx < 0 || ly < 0 {
            return None;
        }
        self.image.pixel_at(lx as u32, ly as u32)
    }
}

/// Top-level visible window candidate ordered front-to-back (z-order) for Smart Region detection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    pub id: u64,
    pub title: String,
    pub bounds: Rect,
}

/// Result produced by the interactive capture overlay (Unified PrintScreen entry point).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlaySelection {
    /// Copy cropped region directly to clipboard (+ optional auto-save / Preview Editor).
    CopyRegion(Rect),
    /// Explicitly save cropped region to file (+ optional auto-copy).
    SaveRegion(Rect),
    /// User selected Video Recording mode on the unified top bar and picked a region.
    RecordRegion(Rect),
    /// User selected Scrolling Capture mode on the unified top bar and picked a region.
    ScrollRegion(Rect),
    /// User selected OCR / QR mode on the unified top bar and picked a region.
    OcrRegion(Rect),
    /// User clicked Pin Clipboard directly on the unified top bar.
    PinClipboard,
    /// User clicked Settings directly on the unified top bar.
    OpenSettings,
    /// User pressed `C` to copy hovered pixel color (`#RRGGBB`).
    CopyColor(ColorRgba),
    /// User pressed `Esc` or right-clicked to cancel.
    Cancelled,
}

/// Find the topmost window in z-order whose bounds contain `(x, y)`.
pub fn find_window_at_point(windows: &[WindowInfo], x: i32, y: i32) -> Option<Rect> {
    let pt = crate::geometry::Point { x, y };
    windows
        .iter()
        .find(|w| !w.bounds.is_empty() && w.bounds.contains(pt))
        .map(|w| w.bounds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_handles_multi_monitor_negative_virtual_origin() {
        // Desktop starts at x = -1920 (secondary monitor on left)
        let img = PixelBuffer::new_solid(3840, 1080, ColorRgba::rgb(10, 20, 30)).expect("solid");
        let desktop = CapturedDesktop {
            bounds: Rect::new(-1920, 0, 3840, 1080),
            image: img,
        };

        let cropped = desktop
            .crop_screen_rect(Rect::new(-1000, 100, 200, 150))
            .expect("crop ok");
        assert_eq!(cropped.width(), 200);
        assert_eq!(cropped.height(), 150);
        assert_eq!(cropped.pixel_at(0, 0), Some(ColorRgba::rgb(10, 20, 30)));
        assert_eq!(
            desktop.pixel_at_screen(-1920, 0),
            Some(ColorRgba::rgb(10, 20, 30))
        );
    }

    #[test]
    fn crop_clamps_out_of_bounds_and_rejects_disjoint_rect() {
        let img = PixelBuffer::new_solid(100, 100, ColorRgba::rgb(1, 2, 3)).expect("solid");
        let clamped = img.crop(Rect::new(-10, -10, 50, 50)).expect("clamped");
        assert_eq!(clamped.width(), 40);
        assert_eq!(clamped.height(), 40);

        let err = img
            .crop(Rect::new(200, 200, 10, 10))
            .expect_err("disjoint must fail");
        assert_eq!(err, DomainError::EmptyCaptureRegion);
    }

    #[test]
    fn bgra_to_rgba_and_rgb_swaps_channels_correctly() {
        let img = PixelBuffer::new_solid(2, 1, ColorRgba::new(0x11, 0x22, 0x33, 0xFF)).expect("ok");
        assert_eq!(
            img.to_rgba_tight(),
            vec![0x11, 0x22, 0x33, 0xFF, 0x11, 0x22, 0x33, 0xFF]
        );
        assert_eq!(img.to_rgb_tight(), vec![0x11, 0x22, 0x33, 0x11, 0x22, 0x33]);
    }

    #[test]
    fn smart_window_detection_picks_topmost_z_order_window() {
        let windows = vec![
            WindowInfo {
                id: 1,
                title: "Foreground Modal".to_string(),
                bounds: Rect::new(100, 100, 300, 200),
            },
            WindowInfo {
                id: 2,
                title: "Background Browser".to_string(),
                bounds: Rect::new(0, 0, 1920, 1080),
            },
        ];

        assert_eq!(
            find_window_at_point(&windows, 150, 150),
            Some(Rect::new(100, 100, 300, 200))
        );
        assert_eq!(
            find_window_at_point(&windows, 50, 50),
            Some(Rect::new(0, 0, 1920, 1080))
        );
        assert_eq!(find_window_at_point(&windows, -10, -10), None);
    }
}
