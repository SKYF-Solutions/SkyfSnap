//! Pure-Rust Vertical Scrolling Capture Stitcher (`PureRustScrollStitcher`).
//!
//! Automatically detects and ignores fixed top navbars/headers and fixed bottom footers/taskbars
//! so sticky web headers are NEVER duplicated in the middle of a stitched scrolling screenshot.

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::utilities::ImageStitcherPort;
use skyfsnap_domain::image::PixelBuffer;

#[derive(Default)]
pub struct PureRustScrollStitcher;

impl PureRustScrollStitcher {
    pub fn new() -> Self {
        Self
    }
}

impl ImageStitcherPort for PureRustScrollStitcher {
    fn stitch_vertical(&self, frames: &[PixelBuffer]) -> AppResult<PixelBuffer> {
        if frames.is_empty() {
            return Err(ApplicationError::Capture(
                "scroll stitcher received 0 frames".to_string(),
            ));
        }
        if frames.len() == 1 {
            return Ok(frames[0].clone());
        }

        let w = frames[0].width();
        let h = frames[0].height();
        if w == 0 || h < 16 {
            return Ok(frames[0].clone());
        }
        for f in &frames[1..] {
            if f.width() != w || f.height() != h {
                return Err(ApplicationError::Capture(
                    "scroll frames must share identical dimensions".to_string(),
                ));
            }
        }

        // 1. Detect sticky top header & sticky bottom footer shared identically across frames[0] & frames[1].
        let (static_top, static_bottom) = detect_static_margins(&frames[0], &frames[1]);
        let scroll_top = static_top;
        let scroll_bottom = h.saturating_sub(static_bottom);
        if scroll_bottom <= scroll_top + 16 {
            return Ok(frames[0].clone());
        }

        let row_bytes = (w as usize) * 4;
        // Start output canvas with top header + first frame's scrollable body.
        let mut out_rows: Vec<u8> = Vec::with_capacity(row_bytes * (h as usize) * frames.len());
        out_rows.extend_from_slice(&frames[0].bgra_bytes()[..row_bytes * (scroll_bottom as usize)]);

        // 2. For each subsequent frame, match overlap inside the scrollable viewport and append new rows.
        for pair in frames.windows(2) {
            let prev = &pair[0];
            let curr = &pair[1];
            let scroll_h = (scroll_bottom - scroll_top) as usize;

            let Some(new_rows_start) = find_stitch_row(prev, curr, scroll_top as usize, scroll_h)
            else {
                // Identical frame (reached bottom of page) or no valid downward scroll.
                continue;
            };

            if new_rows_start < scroll_bottom as usize {
                let start_byte = new_rows_start * row_bytes;
                let end_byte = (scroll_bottom as usize) * row_bytes;
                out_rows.extend_from_slice(&curr.bgra_bytes()[start_byte..end_byte]);
            }
        }

        // 3. Re-attach sticky bottom footer once at the very end.
        if static_bottom > 0 {
            let footer_start = (scroll_bottom as usize) * row_bytes;
            let last = &frames[frames.len() - 1];
            out_rows.extend_from_slice(&last.bgra_bytes()[footer_start..]);
        }

        let total_h = (out_rows.len() / row_bytes) as u32;
        PixelBuffer::from_bgra(w, total_h, w * 4, out_rows)
            .map_err(|e| ApplicationError::Capture(format!("stitch buffer error: {e}")))
    }
}

/// Detect contiguous identical rows at the top (sticky header) and bottom (sticky footer)
/// between two consecutive frames, capped at 35% of frame height so scroll body remains intact.
fn detect_static_margins(a: &PixelBuffer, b: &PixelBuffer) -> (u32, u32) {
    let h = a.height();
    let max_margin = (h * 35) / 100;

    let mut top = 0u32;
    while top < max_margin && row_sad(a, top as usize, b, top as usize) <= 2 {
        top += 1;
    }

    let mut bottom = 0u32;
    while bottom < max_margin
        && top + bottom + 24 < h
        && row_sad(a, (h - 1 - bottom) as usize, b, (h - 1 - bottom) as usize) <= 2
    {
        bottom += 1;
    }

    (top, bottom)
}

/// Locate where the bottom template strip of `prev`'s scroll region reappears in `curr`.
/// Returns the row index in `curr` where **new** non-overlapping content begins.
fn find_stitch_row(
    prev: &PixelBuffer,
    curr: &PixelBuffer,
    scroll_top: usize,
    scroll_h: usize,
) -> Option<usize> {
    let scroll_bottom = scroll_top + scroll_h;
    // Use a 24-row (or smaller) anchor template from the bottom of `prev`'s scroll region.
    let template_h = (scroll_h / 4).clamp(8, 28);
    let template_start = scroll_bottom - template_h;

    // Check if frame did not scroll at all (template stays at the exact same position).
    let zero_shift_err = strip_sad(prev, template_start, curr, template_start, template_h);
    if zero_shift_err <= 2 {
        return None;
    }

    // Search upward in `curr` (`curr_y < template_start`) for the best matching position.
    let mut best_y = None;
    let mut best_err = u64::MAX;

    for curr_y in scroll_top..template_start {
        let err = strip_sad(prev, template_start, curr, curr_y, template_h);
        if err < best_err {
            best_err = err;
            best_y = Some(curr_y);
            if err == 0 {
                break;
            }
        }
    }

    // Accept match if average per-pixel RGB channel diff is low (<= 14 out of 255).
    if let Some(matched_y) = best_y {
        if best_err <= 14 {
            let new_start = matched_y + template_h;
            if new_start < scroll_bottom {
                return Some(new_start);
            }
        }
    }

    // Fallback: user scrolled further than one viewport height; append full scroll body.
    Some(scroll_top)
}

/// Mean absolute channel difference (0..255) across two rows using horizontal sub-sampling.
fn row_sad(a: &PixelBuffer, ya: usize, b: &PixelBuffer, yb: usize) -> u64 {
    let w = a.width() as usize;
    let step = (w / 64).max(1);
    let stride = a.stride() as usize;
    let ab = &a.bgra_bytes()[ya * stride..ya * stride + w * 4];
    let bb = &b.bgra_bytes()[yb * stride..yb * stride + w * 4];

    let mut diff = 0u64;
    let mut samples = 0u64;
    let mut x = 0usize;
    while x < w {
        let i = x * 4;
        diff += ab[i].abs_diff(bb[i]) as u64
            + ab[i + 1].abs_diff(bb[i + 1]) as u64
            + ab[i + 2].abs_diff(bb[i + 2]) as u64;
        samples += 3;
        x += step;
    }
    diff.checked_div(samples).unwrap_or(0)
}

fn strip_sad(a: &PixelBuffer, ya: usize, b: &PixelBuffer, yb: usize, rows: usize) -> u64 {
    let mut total = 0u64;
    for r in 0..rows {
        total += row_sad(a, ya + r, b, yb + r);
    }
    total.checked_div(rows as u64).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a synthetic tall document (with distinct colorful rows) and slice a viewport
    /// with a fixed top header and fixed bottom footer at various scroll offsets.
    fn render_viewport(
        width: u32,
        view_h: u32,
        header_h: u32,
        footer_h: u32,
        scroll_y: u32,
    ) -> PixelBuffer {
        let mut buf = vec![0u8; (width * view_h * 4) as usize];
        for y in 0..view_h {
            let (b, g, r) = if y < header_h {
                (200u8, 40u8, 40u8) // Sticky header
            } else if y >= view_h - footer_h {
                (40u8, 40u8, 200u8) // Sticky footer
            } else {
                let doc_y = (y - header_h) + scroll_y;
                // Distinct deterministic non-repeating stripe pattern per document row
                (
                    ((doc_y * 17 + 13) % 251) as u8,
                    ((doc_y * 37 + 59) % 251) as u8,
                    ((doc_y * 73 + 97) % 251) as u8,
                )
            };
            for x in 0..width {
                let i = ((y * width + x) * 4) as usize;
                buf[i] = b;
                buf[i + 1] = g;
                buf[i + 2] = r;
                buf[i + 3] = 255;
            }
        }
        PixelBuffer::from_bgra(width, view_h, width * 4, buf).expect("viewport")
    }

    #[test]
    fn stitches_overlapping_frames_and_strips_duplicate_sticky_header_and_footer() {
        let header_h = 16;
        let footer_h = 12;
        let view_h = 120;
        let f1 = render_viewport(160, view_h, header_h, footer_h, 0);
        let f2 = render_viewport(160, view_h, header_h, footer_h, 50);
        let f3 = render_viewport(160, view_h, header_h, footer_h, 100);
        // Duplicate last frame (simulates reaching page bottom)
        let f4 = render_viewport(160, view_h, header_h, footer_h, 100);

        let stitched = PureRustScrollStitcher::new()
            .stitch_vertical(&[f1, f2, f3, f4])
            .expect("stitch");

        // Expected total height = 16 (header) + (120 - 16 - 12) + 50 + 50 + 12 (footer) = 220
        assert_eq!(stitched.width(), 160);
        assert_eq!(stitched.height(), 220);

        // Verify top header appears at y=0, bottom footer appears at y=219, and middle has doc row 100
        let top_px = stitched.pixel_at(10, 4).expect("top");
        assert_eq!((top_px.r, top_px.g, top_px.b), (40, 40, 200));

        let bottom_px = stitched.pixel_at(10, 215).expect("bottom");
        assert_eq!((bottom_px.r, bottom_px.g, bottom_px.b), (200, 40, 40));

        let mid_doc_y = 100u32;
        let mid_px = stitched.pixel_at(10, header_h + mid_doc_y).expect("mid");
        assert_eq!(
            (mid_px.b, mid_px.g, mid_px.r),
            (
                ((mid_doc_y * 17 + 13) % 251) as u8,
                ((mid_doc_y * 37 + 59) % 251) as u8,
                ((mid_doc_y * 73 + 97) % 251) as u8,
            )
        );
    }
}
