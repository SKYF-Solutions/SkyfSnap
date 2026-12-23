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

impl AnnotationShape {
    pub fn is_step_badge(&self) -> bool {
        matches!(self, Self::StepBadge { .. })
    }
}
