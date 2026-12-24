//! Resolution-independent vector annotation shapes expressed in image-local pixel coordinates.

use crate::color::ColorRgba;
use crate::geometry::{Point, Rect};

#[derive(Debug, Clone, PartialEq)]
pub enum AnnotationShape {
    Freehand {
        points: Vec<Point>,
        color: ColorRgba,
        thickness: f32,
    },
    Highlighter {
        points: Vec<Point>,
        color: ColorRgba,
        thickness: f32,
    },
    Arrow {
        start: Point,
        end: Point,
        color: ColorRgba,
        thickness: f32,
    },
    Rectangle {
        rect: Rect,
        color: ColorRgba,
        thickness: f32,
    },
    Ellipse {
        rect: Rect,
        color: ColorRgba,
        thickness: f32,
    },
    Text {
        position: Point,
        text: String,
        color: ColorRgba,
        font_size: f32,
        with_backdrop: bool,
    },
    StepBadge {
        center: Point,
        number: u32,
        color: ColorRgba,
        radius: f32,
    },
    Blur {
        rect: Rect,
        block_size: u32,
    },
    Spotlight {
        rect: Rect,
    },
}

/// Smallest and largest sizes reachable by dragging a handle.
const FONT_RANGE: (f32, f32) = (10.0, 400.0);
const BADGE_RANGE: (f32, f32) = (8.0, 200.0);

impl AnnotationShape {
    pub fn is_step_badge(&self) -> bool {
        matches!(self, Self::StepBadge { .. })
    }

    /// Copy of this shape moved by a pixel offset.
    pub fn translated(&self, dx: i32, dy: i32) -> Self {
        let mv = |p: &mut Point| {
            p.x += dx;
            p.y += dy;
        };
        let mut s = self.clone();
        match &mut s {
            Self::Freehand { points, .. } | Self::Highlighter { points, .. } => {
                points.iter_mut().for_each(mv);
            }
            Self::Arrow { start, end, .. } => {
                mv(start);
                mv(end);
            }
            Self::Text { position: p, .. } | Self::StepBadge { center: p, .. } => mv(p),
            Self::Rectangle { rect, .. }
            | Self::Ellipse { rect, .. }
            | Self::Blur { rect, .. }
            | Self::Spotlight { rect } => {
                rect.x += dx;
                rect.y += dy;
            }
        }
        s
    }

    /// Geometric bounds, or `None` for text, whose extent only a text engine can measure.
    pub fn bounds(&self) -> Option<Rect> {
        match self {
            Self::Freehand { points, .. } | Self::Highlighter { points, .. } => {
                let first = *points.first()?;
                let (lo, hi) = points.iter().fold((first, first), |(lo, hi), p| {
                    (
                        Point {
                            x: lo.x.min(p.x),
                            y: lo.y.min(p.y),
                        },
                        Point {
                            x: hi.x.max(p.x),
                            y: hi.y.max(p.y),
                        },
                    )
                });
                Some(Rect::from_points(lo, hi))
            }
            Self::Arrow { start, end, .. } => Some(Rect::from_points(*start, *end)),
            Self::Rectangle { rect, .. }
            | Self::Ellipse { rect, .. }
            | Self::Blur { rect, .. }
            | Self::Spotlight { rect } => Some(*rect),
            Self::StepBadge { center, radius, .. } => {
                let r = radius.round() as i32;
                Some(Rect::new(
                    center.x - r,
                    center.y - r,
                    (r * 2) as u32,
                    (r * 2) as u32,
                ))
            }
            Self::Text { .. } => None,
        }
    }

    /// Whether `p` touches the visible part of the shape. Outlines are only hit near their line,
    /// so new annotations can still be started inside a box. `bounds` is the measured extent.
    pub fn is_hit(&self, bounds: Rect, p: Point, tolerance: f32) -> bool {
        match self {
            Self::Freehand {
                points, thickness, ..
            }
            | Self::Highlighter {
                points, thickness, ..
            } => {
                let reach = thickness * 0.5 + tolerance;
                match points.as_slice() {
                    [only] => segment_distance(p, *only, *only) <= reach,
                    many => many
                        .windows(2)
                        .any(|w| segment_distance(p, w[0], w[1]) <= reach),
                }
            }
            Self::Arrow {
                start,
                end,
                thickness,
                ..
            } => segment_distance(p, *start, *end) <= thickness * 0.5 + tolerance,
            Self::StepBadge { center, radius, .. } => {
                segment_distance(p, *center, *center) <= radius + tolerance
            }
            Self::Text { .. } | Self::Blur { .. } => within(bounds, p, tolerance),
            Self::Rectangle { thickness, .. } | Self::Ellipse { thickness, .. } => {
                let reach = thickness * 0.5 + tolerance;
                if matches!(self, Self::Ellipse { .. }) {
                    on_ellipse(bounds, p, reach)
                } else {
                    within(bounds, p, reach) && !within(bounds, p, -reach)
                }
            }
            Self::Spotlight { .. } => {
                within(bounds, p, tolerance) && !within(bounds, p, -tolerance)
            }
        }
    }

    /// Resize handles: corners for areas (clockwise from top-left), both ends of an arrow, and the
    /// bottom-right corner for text and badges, which scale as a whole.
    pub fn handles(&self, bounds: Rect) -> Vec<Point> {
        let (l, t, r, b) = (bounds.x, bounds.y, bounds.right(), bounds.bottom());
        match self {
            Self::Rectangle { .. }
            | Self::Ellipse { .. }
            | Self::Blur { .. }
            | Self::Spotlight { .. } => vec![
                Point { x: l, y: t },
                Point { x: r, y: t },
                Point { x: r, y: b },
                Point { x: l, y: b },
            ],
            Self::Arrow { start, end, .. } => vec![*start, *end],
            Self::Text { .. } | Self::StepBadge { .. } => vec![Point { x: r, y: b }],
            Self::Freehand { .. } | Self::Highlighter { .. } => Vec::new(),
        }
    }

    /// Copy of this shape after dragging `handle` (an index into [`Self::handles`]) to `p`.
    /// `bounds` is the extent before the drag.
    pub fn with_handle_at(&self, bounds: Rect, handle: usize, p: Point) -> Self {
        let mut s = self.clone();
        match &mut s {
            Self::Rectangle { rect, .. }
            | Self::Ellipse { rect, .. }
            | Self::Blur { rect, .. }
            | Self::Spotlight { rect } => {
                if let Some(anchor) = self.handles(bounds).get((handle + 2) % 4) {
                    let new = Rect::from_points(*anchor, p);
                    *rect = Rect::new(new.x, new.y, new.width.max(3), new.height.max(3));
                }
            }
            Self::Arrow { start, end, .. } => {
                if handle == 0 {
                    *start = p;
                } else {
                    *end = p;
                }
            }
            Self::Text { font_size, .. } => {
                let ratio = (p.x - bounds.x).max(1) as f32 / bounds.width.max(1) as f32;
                *font_size = (*font_size * ratio).clamp(FONT_RANGE.0, FONT_RANGE.1);
            }
            Self::StepBadge { center, radius, .. } => {
                let reach = (p.x - center.x).max(p.y - center.y) as f32;
                *radius = reach.clamp(BADGE_RANGE.0, BADGE_RANGE.1);
            }
            Self::Freehand { .. } | Self::Highlighter { .. } => {}
        }
        s
    }

    /// Recolor the shape; returns `false` for shapes that have no color.
    pub fn set_color(&mut self, new: ColorRgba) -> bool {
        match self {
            Self::Freehand { color, .. }
            | Self::Highlighter { color, .. }
            | Self::Arrow { color, .. }
            | Self::Rectangle { color, .. }
            | Self::Ellipse { color, .. }
            | Self::Text { color, .. }
            | Self::StepBadge { color, .. } => {
                *color = new;
                true
            }
            Self::Blur { .. } | Self::Spotlight { .. } => false,
        }
    }
}

fn within(r: Rect, p: Point, grow: f32) -> bool {
    let (x, y) = (p.x as f32, p.y as f32);
    x >= r.x as f32 - grow
        && x <= r.right() as f32 + grow
        && y >= r.y as f32 - grow
        && y <= r.bottom() as f32 + grow
}

fn on_ellipse(r: Rect, p: Point, reach: f32) -> bool {
    let (rx, ry) = (r.width as f32 * 0.5, r.height as f32 * 0.5);
    let (dx, dy) = (p.x as f32 - r.x as f32 - rx, p.y as f32 - r.y as f32 - ry);
    let inside = |grow: f32| {
        let (a, b) = (rx + grow, ry + grow);
        a > 0.0 && b > 0.0 && (dx / a).powi(2) + (dy / b).powi(2) <= 1.0
    };
    inside(reach) && !inside(-reach)
}

fn segment_distance(p: Point, a: Point, b: Point) -> f32 {
    let (px, py) = ((p.x - a.x) as f32, (p.y - a.y) as f32);
    let (dx, dy) = ((b.x - a.x) as f32, (b.y - a.y) as f32);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        ((px * dx + py * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (px - t * dx).hypot(py - t * dy)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: ColorRgba = ColorRgba::rgb(255, 0, 0);

    fn pt(x: i32, y: i32) -> Point {
        Point { x, y }
    }

    fn arrow() -> AnnotationShape {
        AnnotationShape::Arrow {
            start: pt(10, 10),
            end: pt(110, 10),
            color: RED,
            thickness: 4.0,
        }
    }

    fn boxed() -> AnnotationShape {
        AnnotationShape::Rectangle {
            rect: Rect::new(100, 100, 200, 100),
            color: RED,
            thickness: 4.0,
        }
    }

    #[test]
    fn moving_shifts_every_point_of_the_shape() {
        let ink = AnnotationShape::Freehand {
            points: vec![pt(0, 0), pt(5, 9)],
            color: RED,
            thickness: 2.0,
        };
        assert_eq!(
            ink.translated(10, -4).bounds(),
            Some(Rect::new(10, -4, 5, 9))
        );
        assert_eq!(
            arrow().translated(5, 5).handles(Rect::default()),
            vec![pt(15, 15), pt(115, 15)]
        );
    }

    #[test]
    fn outlines_are_hit_on_the_line_only() {
        let s = boxed();
        let b = s.bounds().unwrap();
        assert!(s.is_hit(b, pt(100, 150), 5.0));
        assert!(!s.is_hit(b, pt(200, 150), 5.0), "inside stays drawable");
        assert!(!s.is_hit(b, pt(80, 150), 5.0));

        let a = arrow();
        assert!(a.is_hit(a.bounds().unwrap(), pt(60, 14), 5.0));
        assert!(!a.is_hit(a.bounds().unwrap(), pt(60, 40), 5.0));
    }

    #[test]
    fn dragging_a_corner_keeps_the_opposite_one_fixed() {
        let s = boxed();
        let b = s.bounds().unwrap();
        // Top-left handle.
        assert_eq!(
            s.with_handle_at(b, 0, pt(50, 80)).bounds(),
            Some(Rect::new(50, 80, 250, 120))
        );
        // Bottom-right handle, dragged past the anchor, flips instead of underflowing.
        assert_eq!(
            s.with_handle_at(b, 2, pt(60, 70)).bounds(),
            Some(Rect::new(60, 70, 40, 30))
        );
    }

    #[test]
    fn dragging_an_arrow_end_moves_only_that_end() {
        let a = arrow();
        let moved = a.with_handle_at(a.bounds().unwrap(), 1, pt(90, 80));
        assert_eq!(moved.handles(Rect::default()), vec![pt(10, 10), pt(90, 80)]);
    }
}
