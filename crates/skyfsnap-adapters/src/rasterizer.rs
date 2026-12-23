//! Cross-platform pure-Rust vector annotation rasterizer (`CanvasRasterizerPort`).
//! Used for deterministic Golden Pixel Tests and cross-platform export fallback.

use skyfsnap_application::error::AppResult;
use skyfsnap_application::ports::capture::CanvasRasterizerPort;
use skyfsnap_domain::annotation::{AnnotationCanvas, AnnotationShape};
use skyfsnap_domain::color::ColorRgba;
use skyfsnap_domain::geometry::{Point, Rect};
use skyfsnap_domain::image::PixelBuffer;

#[derive(Default)]
pub struct PureRustCanvasRasterizer;

impl PureRustCanvasRasterizer {
    pub fn new() -> Self {
        Self
    }
}

impl CanvasRasterizerPort for PureRustCanvasRasterizer {
    fn rasterize(&self, base: &PixelBuffer, canvas: &AnnotationCanvas) -> AppResult<PixelBuffer> {
        if canvas.is_empty() {
            return Ok(base.clone());
        }
        let w = base.width();
        let h = base.height();
        let stride = w * 4;
        let mut buf = vec![0u8; (stride as usize) * (h as usize)];
        for y in 0..h as usize {
            let src_start = y * (base.stride() as usize);
            let dst_start = y * (stride as usize);
            buf[dst_start..dst_start + stride as usize]
                .copy_from_slice(&base.bgra_bytes()[src_start..src_start + stride as usize]);
        }

        let mut surface = Surface {
            width: w,
            height: h,
            stride,
            bgra: buf,
        };

        for shape in canvas.shapes() {
            match shape {
                AnnotationShape::Spotlight { rect } => surface.apply_spotlight(*rect),
                AnnotationShape::Blur { rect, block_size } => {
                    surface.apply_mosaic_blur(*rect, (*block_size).max(4))
                }
                AnnotationShape::Highlighter {
                    points,
                    color,
                    thickness,
                } => {
                    let translucent = ColorRgba::new(color.r, color.g, color.b, 110);
                    surface.draw_polyline(points, translucent, (*thickness).max(12.0));
                }
                AnnotationShape::Freehand {
                    points,
                    color,
                    thickness,
                } => surface.draw_polyline(points, *color, (*thickness).max(1.5)),
                AnnotationShape::Rectangle {
                    rect,
                    color,
                    thickness,
                } => surface.draw_rect_outline(*rect, *color, (*thickness).max(1.5)),
                AnnotationShape::Ellipse {
                    rect,
                    color,
                    thickness,
                } => surface.draw_ellipse_outline(*rect, *color, (*thickness).max(1.5)),
                AnnotationShape::Arrow {
                    start,
                    end,
                    color,
                    thickness,
                } => surface.draw_arrow(*start, *end, *color, (*thickness).max(2.0)),
                AnnotationShape::StepBadge {
                    center,
                    color,
                    radius,
                    ..
                } => {
                    surface.fill_circle(*center, *radius + 1.5, ColorRgba::rgb(255, 255, 255));
                    surface.fill_circle(*center, *radius, *color);
                }
                AnnotationShape::Text {
                    position,
                    text,
                    color,
                    font_size,
                    with_backdrop,
                } => {
                    if *with_backdrop && !text.is_empty() {
                        let est_w =
                            ((text.chars().count() as f32) * (*font_size * 0.6) + 12.0) as u32;
                        let est_h = (*font_size * 1.4) as u32;
                        surface.fill_rect(
                            Rect::new(position.x - 4, position.y - 2, est_w, est_h),
                            ColorRgba::new(15, 18, 24, 210),
                        );
                    }
                    // Marker dot at origin for deterministic pure-Rust tests; OS DirectWrite/CoreText
                    // renders full Unicode/Vietnamese glyphs in native editor export.
                    surface.fill_circle(*position, 2.0, *color);
                }
            }
        }

        Ok(PixelBuffer::from_bgra(w, h, stride, surface.bgra)?)
    }
}

struct Surface {
    width: u32,
    height: u32,
    stride: u32,
    bgra: Vec<u8>,
}

impl Surface {
    fn blend_pixel(&mut self, x: i32, y: i32, color: ColorRgba) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let idx = (y as usize) * (self.stride as usize) + (x as usize) * 4;
        let a = u32::from(color.a);
        if a == 255 {
            self.bgra[idx] = color.b;
            self.bgra[idx + 1] = color.g;
            self.bgra[idx + 2] = color.r;
            self.bgra[idx + 3] = 255;
            return;
        }
        let inv = 255 - a;
        self.bgra[idx] = ((u32::from(color.b) * a + u32::from(self.bgra[idx]) * inv) / 255) as u8;
        self.bgra[idx + 1] =
            ((u32::from(color.g) * a + u32::from(self.bgra[idx + 1]) * inv) / 255) as u8;
        self.bgra[idx + 2] =
            ((u32::from(color.r) * a + u32::from(self.bgra[idx + 2]) * inv) / 255) as u8;
        self.bgra[idx + 3] = 255;
    }

    fn fill_rect(&mut self, rect: Rect, color: ColorRgba) {
        let x0 = rect.x.max(0);
        let y0 = rect.y.max(0);
        let x1 = rect.right().min(self.width as i32);
        let y1 = rect.bottom().min(self.height as i32);
        for y in y0..y1 {
            for x in x0..x1 {
                self.blend_pixel(x, y, color);
            }
        }
    }

    fn apply_spotlight(&mut self, keep: Rect) {
        let dim = ColorRgba::new(0, 0, 0, 140);
        for y in 0..self.height as i32 {
            for x in 0..self.width as i32 {
                if !keep.contains(Point { x, y }) {
                    self.blend_pixel(x, y, dim);
                }
            }
        }
    }

    fn apply_mosaic_blur(&mut self, rect: Rect, block: u32) {
        let x0 = rect.x.max(0);
        let y0 = rect.y.max(0);
        let x1 = rect.right().min(self.width as i32);
        let y1 = rect.bottom().min(self.height as i32);
        let step = block as i32;

        let mut by = y0;
        while by < y1 {
            let mut bx = x0;
            while bx < x1 {
                let end_x = (bx + step).min(x1);
                let end_y = (by + step).min(y1);
                let (mut sb, mut sg, mut sr, mut count) = (0u64, 0u64, 0u64, 0u64);
                for y in by..end_y {
                    for x in bx..end_x {
                        let idx = (y as usize) * (self.stride as usize) + (x as usize) * 4;
                        sb += u64::from(self.bgra[idx]);
                        sg += u64::from(self.bgra[idx + 1]);
                        sr += u64::from(self.bgra[idx + 2]);
                        count += 1;
                    }
                }
                if let (Some(r), Some(g), Some(b)) = (
                    sr.checked_div(count),
                    sg.checked_div(count),
                    sb.checked_div(count),
                ) {
                    let avg = ColorRgba::rgb(r as u8, g as u8, b as u8);
                    for y in by..end_y {
                        for x in bx..end_x {
                            self.blend_pixel(x, y, avg);
                        }
                    }
                }
                bx += step;
            }
            by += step;
        }
    }

    fn fill_circle(&mut self, center: Point, radius: f32, color: ColorRgba) {
        let r_ceil = radius.ceil() as i32;
        let r_sq = radius * radius;
        for dy in -r_ceil..=r_ceil {
            for dx in -r_ceil..=r_ceil {
                if (dx * dx + dy * dy) as f32 <= r_sq {
                    self.blend_pixel(center.x + dx, center.y + dy, color);
                }
            }
        }
    }

    fn draw_segment(&mut self, a: Point, b: Point, color: ColorRgba, thickness: f32) {
        let dx = (b.x - a.x) as f32;
        let dy = (b.y - a.y) as f32;
        let steps = dx.abs().max(dy.abs()).max(1.0) as i32;
        let radius = (thickness * 0.5).max(0.75);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let pt = Point {
                x: (a.x as f32 + dx * t).round() as i32,
                y: (a.y as f32 + dy * t).round() as i32,
            };
            self.fill_circle(pt, radius, color);
        }
    }

    fn draw_polyline(&mut self, points: &[Point], color: ColorRgba, thickness: f32) {
        if points.len() == 1 {
            self.fill_circle(points[0], (thickness * 0.5).max(1.0), color);
            return;
        }
        for pair in points.windows(2) {
            self.draw_segment(pair[0], pair[1], color, thickness);
        }
    }

    fn draw_rect_outline(&mut self, rect: Rect, color: ColorRgba, thickness: f32) {
        let tl = Point {
            x: rect.x,
            y: rect.y,
        };
        let tr = Point {
            x: rect.right(),
            y: rect.y,
        };
        let br = Point {
            x: rect.right(),
            y: rect.bottom(),
        };
        let bl = Point {
            x: rect.x,
            y: rect.bottom(),
        };
        self.draw_segment(tl, tr, color, thickness);
        self.draw_segment(tr, br, color, thickness);
        self.draw_segment(br, bl, color, thickness);
        self.draw_segment(bl, tl, color, thickness);
    }

    fn draw_ellipse_outline(&mut self, rect: Rect, color: ColorRgba, thickness: f32) {
        let cx = rect.x as f32 + rect.width as f32 * 0.5;
        let cy = rect.y as f32 + rect.height as f32 * 0.5;
        let rx = (rect.width as f32 * 0.5).max(1.0);
        let ry = (rect.height as f32 * 0.5).max(1.0);
        let segments = ((rx + ry) * 2.0).clamp(32.0, 256.0) as usize;
        let radius = (thickness * 0.5).max(0.75);
        for i in 0..segments {
            let angle = (i as f32 / segments as f32) * std::f32::consts::TAU;
            let pt = Point {
                x: (cx + rx * angle.cos()).round() as i32,
                y: (cy + ry * angle.sin()).round() as i32,
            };
            self.fill_circle(pt, radius, color);
        }
    }

    fn draw_arrow(&mut self, start: Point, end: Point, color: ColorRgba, thickness: f32) {
        self.draw_segment(start, end, color, thickness);
        let dx = (end.x - start.x) as f32;
        let dy = (end.y - start.y) as f32;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 2.0 {
            return;
        }
        let ux = dx / len;
        let uy = dy / len;
        let head_len = (thickness * 4.5).clamp(12.0, 26.0);
        let spread = 0.5;
        let left = Point {
            x: (end.x as f32 - head_len * (ux + uy * spread)).round() as i32,
            y: (end.y as f32 - head_len * (uy - ux * spread)).round() as i32,
        };
        let right = Point {
            x: (end.x as f32 - head_len * (ux - uy * spread)).round() as i32,
            y: (end.y as f32 - head_len * (uy + ux * spread)).round() as i32,
        };
        self.draw_segment(end, left, color, thickness);
        self.draw_segment(end, right, color, thickness);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golden_pixel_test_blur_and_spotlight_and_arrow() {
        // 64x64 checkerboard base so blur produces deterministic averaged gray
        let mut bgra = Vec::with_capacity(64 * 64 * 4);
        for y in 0..64 {
            for x in 0..64 {
                let v = if (x + y) % 2 == 0 { 200u8 } else { 100u8 };
                bgra.extend_from_slice(&[v, v, v, 255]);
            }
        }
        let base = PixelBuffer::from_bgra(64, 64, 64 * 4, bgra).expect("base");

        let mut canvas = AnnotationCanvas::new();
        canvas.push(AnnotationShape::Spotlight {
            rect: Rect::new(10, 10, 44, 44),
        });
        canvas.push(AnnotationShape::Blur {
            rect: Rect::new(12, 12, 16, 16),
            block_size: 8,
        });
        canvas.push(AnnotationShape::Arrow {
            start: Point { x: 32, y: 32 },
            end: Point { x: 50, y: 32 },
            color: ColorRgba::rgb(255, 0, 0),
            thickness: 4.0,
        });

        let out = PureRustCanvasRasterizer::new()
            .rasterize(&base, &canvas)
            .expect("rasterize ok");

        // Outside spotlight (0,0) must be dimmed significantly below original 200
        let outside = out.pixel_at(0, 0).expect("px");
        assert!(outside.r < 110, "expected dimmed pixel, got {:?}", outside);

        // Inside blur block (14,14) must be averaged around 150
        let blurred = out.pixel_at(14, 14).expect("px");
        assert!((145..=155).contains(&blurred.r), "got {:?}", blurred);

        // Along arrow shaft (40,32) must be bright red
        let arrow_px = out.pixel_at(40, 32).expect("px");
        assert_eq!(arrow_px, ColorRgba::rgb(255, 0, 0));
    }
}
