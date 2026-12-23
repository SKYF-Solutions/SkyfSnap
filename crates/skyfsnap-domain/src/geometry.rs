//! Pixel-exact geometry primitives supporting multi-monitor negative coordinates & HiDPI scaling.

use crate::error::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// DPI scale factor expressed in integer percentage (100 = 1.0x, 125 = 1.25x, 200 = 2.0x Retina).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DpiScale {
    percent: u32,
}

impl DpiScale {
    pub const STANDARD: Self = Self { percent: 100 };

    pub fn from_percent(percent: u32) -> Result<Self, DomainError> {
        if !(50..=500).contains(&percent) {
            return Err(DomainError::InvalidDpiScale(percent));
        }
        Ok(Self { percent })
    }

    pub const fn percent(self) -> u32 {
        self.percent
    }

    pub fn factor(self) -> f64 {
        f64::from(self.percent) / 100.0
    }

    pub fn logical_to_physical(self, logical: i32) -> i32 {
        ((f64::from(logical)) * self.factor()).round() as i32
    }

    pub fn physical_to_logical(self, physical: i32) -> i32 {
        ((f64::from(physical)) / self.factor()).round() as i32
    }
}

impl Rect {
    pub const fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Construct a normalized `Rect` from any two opposite drag corners (supports negative coords).
    pub fn from_points(a: Point, b: Point) -> Self {
        let left = a.x.min(b.x);
        let top = a.y.min(b.y);
        let right = a.x.max(b.x);
        let bottom = a.y.max(b.y);
        Self {
            x: left,
            y: top,
            width: (right - left) as u32,
            height: (bottom - top) as u32,
        }
    }

    pub const fn right(self) -> i32 {
        self.x + self.width as i32
    }

    pub const fn bottom(self) -> i32 {
        self.y + self.height as i32
    }

    pub const fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    pub fn contains(self, pt: Point) -> bool {
        pt.x >= self.x && pt.x < self.right() && pt.y >= self.y && pt.y < self.bottom()
    }

    /// Compute the intersection of two rectangles (e.g. clamping selection to virtual desktop).
    pub fn intersect(self, other: Self) -> Option<Self> {
        let left = self.x.max(other.x);
        let top = self.y.max(other.y);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        if right > left && bottom > top {
            Some(Self::new(
                left,
                top,
                (right - left) as u32,
                (bottom - top) as u32,
            ))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalized_rect_with_negative_monitor_coordinates() {
        let r = Rect::from_points(Point { x: -100, y: 200 }, Point { x: -500, y: -50 });
        assert_eq!(r, Rect::new(-500, -50, 400, 250));
        assert!(r.contains(Point { x: -500, y: -50 }));
        assert!(!r.contains(Point { x: -100, y: 200 }));
    }

    #[test]
    fn rect_intersection_clamps_properly() {
        let screen = Rect::new(0, 0, 1920, 1080);
        let selection = Rect::new(-20, 100, 200, 300);
        assert_eq!(
            selection.intersect(screen),
            Some(Rect::new(0, 100, 180, 300))
        );
        assert_eq!(Rect::new(2000, 0, 100, 100).intersect(screen), None);
    }

    #[test]
    fn dpi_scaling_conversions() {
        let scale = DpiScale::from_percent(150).expect("valid dpi");
        assert_eq!(scale.logical_to_physical(100), 150);
        assert_eq!(scale.physical_to_logical(150), 100);
        assert!(DpiScale::from_percent(0).is_err());
        assert!(DpiScale::from_percent(900).is_err());
    }
}
