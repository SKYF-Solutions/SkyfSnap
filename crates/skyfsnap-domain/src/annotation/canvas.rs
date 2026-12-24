//! Vector annotation canvas managing shapes, unlimited undo/redo, and automatic `1-2-3` step numbering.

use crate::annotation::shape::AnnotationShape;
use crate::color::ColorRgba;
use crate::geometry::Point;

/// One reversible change. Applying it yields the change that reverts it.
#[derive(Debug, Clone)]
enum Edit {
    Insert(usize, AnnotationShape),
    Remove(usize),
    Replace(usize, AnnotationShape),
}

#[derive(Debug, Clone, Default)]
pub struct AnnotationCanvas {
    shapes: Vec<AnnotationShape>,
    undo_stack: Vec<Edit>,
    redo_stack: Vec<Edit>,
    next_step_number: u32,
}

impl AnnotationCanvas {
    pub fn new() -> Self {
        Self {
            shapes: Vec::new(),
            undo_stack: Vec::new(),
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
        !self.undo_stack.is_empty()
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
        self.record(Edit::Remove(self.shapes.len() - 1));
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
        self.record(Edit::Remove(self.shapes.len() - 1));
        num
    }

    /// Remove one shape, whatever its position in the stacking order.
    pub fn remove(&mut self, index: usize) -> bool {
        if index >= self.shapes.len() {
            return false;
        }
        let revert = self.apply(Edit::Remove(index));
        self.record(revert);
        true
    }

    /// Replace one shape as a single undoable step.
    pub fn replace(&mut self, index: usize, shape: AnnotationShape) -> bool {
        if index >= self.shapes.len() {
            return false;
        }
        let revert = self.apply(Edit::Replace(index, shape));
        self.record(revert);
        true
    }

    /// Show an intermediate state (e.g. mid-drag) without touching the history. Finish with
    /// [`Self::commit_live`] so the whole gesture undoes at once.
    pub fn set_live(&mut self, index: usize, shape: AnnotationShape) {
        if let Some(slot) = self.shapes.get_mut(index) {
            *slot = shape;
        }
    }

    /// Record a finished [`Self::set_live`] gesture that started from `before`.
    pub fn commit_live(&mut self, index: usize, before: AnnotationShape) {
        if self.shapes.get(index).is_some_and(|now| *now != before) {
            self.record(Edit::Replace(index, before));
        }
    }

    pub fn undo(&mut self) -> bool {
        let Some(edit) = self.undo_stack.pop() else {
            return false;
        };
        let revert = self.apply(edit);
        self.redo_stack.push(revert);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(edit) = self.redo_stack.pop() else {
            return false;
        };
        let revert = self.apply(edit);
        self.undo_stack.push(revert);
        true
    }

    fn record(&mut self, revert: Edit) {
        self.undo_stack.push(revert);
        self.redo_stack.clear();
    }

    fn apply(&mut self, edit: Edit) -> Edit {
        let revert = match edit {
            Edit::Insert(i, shape) => {
                self.shapes.insert(i, shape);
                Edit::Remove(i)
            }
            Edit::Remove(i) => Edit::Insert(i, self.shapes.remove(i)),
            Edit::Replace(i, shape) => {
                Edit::Replace(i, std::mem::replace(&mut self.shapes[i], shape))
            }
        };
        self.recompute_next_step_number();
        revert
    }

    pub fn clear(&mut self) {
        self.shapes.clear();
        self.undo_stack.clear();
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

    #[test]
    fn a_whole_drag_undoes_in_one_step() {
        let mut canvas = AnnotationCanvas::new();
        let at = |x| Point { x, y: 0 };
        canvas.push_next_step_badge(at(0), ColorRgba::rgb(255, 0, 0), 14.0);
        let before = canvas.shapes()[0].clone();
        for x in 1..=30 {
            canvas.set_live(0, before.translated(x, 0));
        }
        canvas.commit_live(0, before.clone());

        assert_eq!(canvas.shapes()[0], before.translated(30, 0));
        assert!(canvas.undo());
        assert_eq!(canvas.shapes()[0], before);
        assert!(canvas.redo());
        assert_eq!(canvas.shapes()[0], before.translated(30, 0));
    }

    #[test]
    fn deleting_from_the_middle_restores_order_and_numbering() {
        let mut canvas = AnnotationCanvas::new();
        for x in 0..3 {
            canvas.push_next_step_badge(Point { x, y: 0 }, ColorRgba::rgb(255, 0, 0), 14.0);
        }
        let original = canvas.shapes().to_vec();

        assert!(canvas.remove(1));
        assert_eq!(canvas.shapes().len(), 2);
        assert!(canvas.remove(1));
        assert_eq!(canvas.next_step_number(), 2);
        assert!(!canvas.remove(7));

        assert!(canvas.undo());
        assert!(canvas.undo());
        assert_eq!(canvas.shapes(), original);
        assert_eq!(canvas.next_step_number(), 4);
    }
}
