//! Outbound ports for screen capture, smart window detection, interactive overlay,
//! clipboard, image encoding, storage, and local clock.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use skyfsnap_domain::action::AppAction;
use skyfsnap_domain::annotation::AnnotationCanvas;
use skyfsnap_domain::beautifier::BeautifierConfig;
use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::image::{CapturedDesktop, OverlaySelection, PixelBuffer, WindowInfo};
use skyfsnap_domain::settings::{AppTheme, ImageFormat};

use crate::error::AppResult;

/// Local timestamp fields used for deterministic filename rendering without pulling chrono.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTimestamp {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

pub trait ClockPort {
    fn now_local(&self) -> LocalTimestamp;
}

/// Captures the full virtual desktop (all monitors, HiDPI-aware) directly from the OS/GPU.
pub trait ScreenCapturePort {
    fn capture_virtual_desktop(&self) -> AppResult<CapturedDesktop>;
}

/// Lists visible top-level windows in front-to-back z-order for Smart Region snapping.
pub trait WindowDetectorPort {
    fn list_visible_windows(&self) -> AppResult<Vec<WindowInfo>>;
    fn active_window_bounds(&self) -> AppResult<Option<Rect>>;
}

/// Presents the full-desktop frozen overlay with Smart Window snapping, magnifier & color picker.
pub trait OverlayUiPort {
    fn select_region(
        &self,
        desktop: &CapturedDesktop,
        windows: &[WindowInfo],
        instant_copy_on_release: bool,
    ) -> AppResult<OverlaySelection>;
}

/// OS clipboard port supporting instant image paste (Zalo/Discord/Slack), text, and file paths (`CF_HDROP`).
pub trait ClipboardPort {
    fn write_image(&self, image: &PixelBuffer, png_bytes: Option<&[u8]>) -> AppResult<()>;
    fn read_image(&self) -> AppResult<Option<PixelBuffer>>;
    fn write_text(&self, text: &str) -> AppResult<()>;
    fn write_file_paths(&self, paths: &[PathBuf]) -> AppResult<()>;
}

/// Cross-platform pure-Rust image encoder (PNG, WebP, JPEG).
pub trait ImageEncoderPort {
    fn encode(&self, image: &PixelBuffer, format: ImageFormat) -> AppResult<Vec<u8>>;
}

/// Saves encoded image/video payloads to disk with collision-safe unique filenames.
pub trait StoragePort {
    fn save_unique(&self, dir: &Path, filename: &str, bytes: &[u8]) -> AppResult<PathBuf>;
    fn reserve_unique_path(&self, dir: &Path, filename: &str) -> AppResult<PathBuf>;
}

/// Interactive callbacks invoked when user clicks action buttons on the floating preview toast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastAction {
    Save,
    CopyAgain,
}

/// Non-blocking floating preview toast displayed right after capture so the user immediately sees
/// what was captured and can Save / Copy / Dismiss with one click.
pub trait PreviewToastPort {
    fn show_capture_preview(
        &self,
        image: &PixelBuffer,
        copied_to_clipboard: bool,
        saved_path: Option<PathBuf>,
        on_save: Box<dyn FnOnce() -> AppResult<PathBuf> + Send + 'static>,
        on_copy: Box<dyn FnOnce() -> AppResult<()> + Send + 'static>,
    );
}

/// Cross-platform pure-Rust vector annotation rasterizer (flattens `AnnotationCanvas` onto `PixelBuffer`).
pub trait CanvasRasterizerPort {
    fn rasterize(&self, base: &PixelBuffer, canvas: &AnnotationCanvas) -> AppResult<PixelBuffer>;
}

/// Cross-platform pure-Rust Showcase Background Beautifier (gradient backdrop + padding + rounded corners + drop shadow).
pub trait ImageBeautifierPort {
    fn apply_beautifier(
        &self,
        image: &PixelBuffer,
        config: &BeautifierConfig,
    ) -> AppResult<PixelBuffer>;
}

/// Callbacks injected by `CaptureRegionUseCase` into the Preview & Annotation Editor window
/// so Copy/Save always pass through Application encoding, clipboard, and collision-safe storage.
pub type CopyRenderedCallback =
    Arc<dyn Fn(&PixelBuffer, BeautifierConfig) -> AppResult<()> + Send + Sync>;
pub type SaveRenderedCallback =
    Arc<dyn Fn(&PixelBuffer, BeautifierConfig) -> AppResult<PathBuf> + Send + Sync>;

pub type OpenSettingsCallback = Arc<dyn Fn() + Send + Sync>;
pub type TriggerActionCallback = Arc<dyn Fn(AppAction) + Send + Sync>;
pub type PinImageCallback = Arc<dyn Fn(PixelBuffer) -> AppResult<()> + Send + Sync>;
pub type SmartRedactCallback = Arc<dyn Fn(&PixelBuffer) -> AppResult<Vec<Rect>> + Send + Sync>;
pub type ScanQrCallback = Arc<dyn Fn(&PixelBuffer) -> AppResult<Vec<String>> + Send + Sync>;
pub type FileSavedCallback = Arc<dyn Fn(&Path, u32, u32) + Send + Sync>;

/// Optional power-tool hooks injected from the Composition Root into the Preview Editor
/// (Settings, Mode Switch / New Capture / Video / Scroll / OCR, Pin to Screen, 1-Click Smart Redact PII, QR Scanner, and Post-Save History/CLI hook).
#[derive(Clone)]
pub struct EditorHooks {
    pub on_open_settings: OpenSettingsCallback,
    pub on_trigger_action: TriggerActionCallback,
    pub on_pin_image: PinImageCallback,
    pub on_smart_redact: SmartRedactCallback,
    pub on_scan_qr: ScanQrCallback,
    pub on_file_saved: FileSavedCallback,
}

impl Default for EditorHooks {
    fn default() -> Self {
        Self {
            on_open_settings: Arc::new(|| {}),
            on_trigger_action: Arc::new(|_| {}),
            on_pin_image: Arc::new(|_| Ok(())),
            on_smart_redact: Arc::new(|_| Ok(Vec::new())),
            on_scan_qr: Arc::new(|_| Ok(Vec::new())),
            on_file_saved: Arc::new(|_, _, _| {}),
        }
    }
}

/// Native interactive Preview & Annotation Editor window opened right after capture
/// (Snipping Tool-style review & markup: pen, highlighter, arrow, box, Vietnamese text, 1-2-3, blur, spotlight, showcase BG, Pin, Smart Redact, QR).
pub trait PreviewEditorPort {
    #[allow(clippy::too_many_arguments)]
    fn open_preview_editor(
        &self,
        base_image: PixelBuffer,
        beautifier: BeautifierConfig,
        theme: AppTheme,
        copied_initial: bool,
        saved_path: Option<PathBuf>,
        on_copy_rendered: CopyRenderedCallback,
        on_save_rendered: SaveRenderedCallback,
        hooks: EditorHooks,
    );
}
