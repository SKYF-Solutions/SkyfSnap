//! Layer 1 (Domain): Vector annotation primitives, styles, shapes, and undo/redo canvas entity.

pub mod canvas;
pub mod shape;
pub mod style;

pub use canvas::AnnotationCanvas;
pub use shape::AnnotationShape;
pub use style::{ToolKind, PALETTE_COLORS};
