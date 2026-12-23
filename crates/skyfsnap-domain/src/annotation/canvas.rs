//! Vector annotation canvas managing shapes, unlimited undo/redo, and automatic `1-2-3` step numbering.

use crate::annotation::shape::AnnotationShape;
use crate::color::ColorRgba;
use crate::geometry::Point;

#[derive(Debug, Clone, Default)]
pub struct AnnotationCanvas {
    shapes: Vec<AnnotationShape>,
    redo_stack: Vec<AnnotationShape>,
    next_step_number: u32,
}

impl AnnotationCanvas {
    pub fn new() -> Self {
        Self {
            shapes: Vec::new(),
            redo_stack: Vec::new(),
            next_step_number: 1,
        }
    }

    pub fn shapes(&self) -> &[AnnotationShape] {
        &self.shapes
    }

    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty()
    }

    pub fn can_undo(&self) -> bool {
        !self.shapes.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn next_step_number(&self) -> u32 {
        self.next_step_number.max(1)
    }

    /// Push a new shape onto the canvas and clear any stale redo history.
    pub fn push(&mut self, shape: AnnotationShape) {
        if let AnnotationShape::StepBadge { number, .. } = shape {
            self.next_step_number = self.next_step_number.max(number + 1);
        }
        self.shapes.push(shape);
        self.redo_stack.clear();
    }

    /// Convenience helper that creates and pushes a `StepBadge` using the next automatic sequence number.
    pub fn push_next_step_badge(&mut self, center: Point, color: ColorRgba, radius: f32) -> u32 {
        let num = self.next_step_number();
        self.next_step_number = num + 1;
        self.shapes.push(AnnotationShape::StepBadge {
            center,
            number: num,
            color,
            radius,
        });
        self.redo_stack.clear();
        num
    }

    pub fn undo(&mut self) -> bool {
        let Some(removed) = self.shapes.pop() else {
            return false;
        };
        self.redo_stack.push(removed);
        self.recompute_next_step_number();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(restored) = self.redo_stack.pop() else {
            return false;
        };
        self.shapes.push(restored);
        self.recompute_next_step_number();
        true
    }

    pub fn clear(&mut self) {
        self.shapes.clear();
        self.redo_stack.clear();
        self.next_step_number = 1;
    }

    fn recompute_next_step_number(&mut self) {
        let max_existing = self
            .shapes
            .iter()
            .filter_map(|s| match s {
                AnnotationShape::StepBadge { number, .. } => Some(*number),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        self.next_step_number = max_existing + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Rect;

    #[test]
    fn undo_redo_and_new_push_clears_redo_stack() {
        let mut canvas = AnnotationCanvas::new();
        assert!(!canvas.can_undo());
        assert!(!canvas.can_redo());

        canvas.push(AnnotationShape::Rectangle {
            rect: Rect::new(10, 10, 50, 40),
            color: ColorRgba::rgb(255, 0, 0),
            thickness: 3.0,
        });
        canvas.push(AnnotationShape::Arrow {
            start: Point { x: 0, y: 0 },
            end: Point { x: 40, y: 40 },
            color: ColorRgba::rgb(0, 255, 0),
            thickness: 3.0,
        });
        assert_eq!(canvas.shapes().len(), 2);

        assert!(canvas.undo());
        assert_eq!(canvas.shapes().len(), 1);
        assert!(canvas.can_redo());

        assert!(canvas.redo());
        assert_eq!(canvas.shapes().len(), 2);
        assert!(!canvas.can_redo());

        assert!(canvas.undo());
        canvas.push(AnnotationShape::Blur {
            rect: Rect::new(5, 5, 20, 20),
            block_size: 8,
        });
        assert!(!canvas.can_redo());
        assert_eq!(canvas.shapes().len(), 2);
    }

    #[test]
    fn step_badge_auto_increments_and_rolls_back_on_undo() {
        let mut canvas = AnnotationCanvas::new();
        assert_eq!(canvas.next_step_number(), 1);

        let n1 =
            canvas.push_next_step_badge(Point { x: 10, y: 10 }, ColorRgba::rgb(255, 0, 0), 14.0);
        let n2 =
            canvas.push_next_step_badge(Point { x: 50, y: 50 }, ColorRgba::rgb(255, 0, 0), 14.0);
        assert_eq!((n1, n2), (1, 2));
        assert_eq!(canvas.next_step_number(), 3);

        assert!(canvas.undo());
        assert_eq!(canvas.next_step_number(), 2);

        assert!(canvas.redo());
        assert_eq!(canvas.next_step_number(), 3);
    }
}
