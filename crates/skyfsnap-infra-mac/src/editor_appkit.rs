//! macOS Preview & Annotation Editor adapter stub (AppKit + CoreGraphics/CoreText in macOS phase).

use std::path::PathBuf;

use skyfsnap_application::ports::capture::{
    CopyRenderedCallback, EditorHooks, PreviewEditorPort, SaveRenderedCallback,
};
use skyfsnap_domain::beautifier::BeautifierConfig;
use skyfsnap_domain::image::PixelBuffer;
use skyfsnap_domain::settings::AppTheme;

#[derive(Default)]
pub struct MacOsPreviewEditor;

impl MacOsPreviewEditor {
    pub fn new() -> Self {
        Self
    }
}

impl PreviewEditorPort for MacOsPreviewEditor {
    fn open_preview_editor(
        &self,
        _base_image: PixelBuffer,
        _beautifier: BeautifierConfig,
        _theme: AppTheme,
        _copied_initial: bool,
        _saved_path: Option<PathBuf>,
        _on_copy_rendered: CopyRenderedCallback,
        _on_save_rendered: SaveRenderedCallback,
        _hooks: EditorHooks,
    ) {
        // Native AppKit preview & markup window will be wired on macOS.
    }
}
