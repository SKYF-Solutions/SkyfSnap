//! In-memory fake implementations for all application outbound ports.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use skyfsnap_application::error::AppResult;
use skyfsnap_application::ports::capture::{
    ClipboardPort, ClockPort, CopyRenderedCallback, EditorHooks, ImageBeautifierPort,
    ImageEncoderPort, LocalTimestamp, OverlayUiPort, PreviewEditorPort, PreviewToastPort,
    SaveRenderedCallback, ScreenCapturePort, StoragePort, WindowDetectorPort,
};
use skyfsnap_application::ports::recording::VideoRecorderPort;
use skyfsnap_application::ports::system::{
    ActionCallback, AliasRegistryPort, ConfigRepositoryPort, MemoryTrimmerPort, SettingsCallbacks,
    SettingsWindowPort, SingleInstanceOutcome, SingleInstancePort, StartupPort, TrayHostPort,
};
use skyfsnap_application::ports::utilities::{
    HistoryEntry, HistoryStorePort, ImageStitcherPort, OcrEnginePort, OcrRecognition,
    PinWindowPort, PostActionHookPort, QrDecoderPort, ScrollCapturePort,
};
use skyfsnap_domain::action::AppAction;
use skyfsnap_domain::beautifier::BeautifierConfig;
use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::image::{CapturedDesktop, OverlaySelection, PixelBuffer, WindowInfo};
use skyfsnap_domain::recording::{RecordingConfig, RecordingSummary};
use skyfsnap_domain::settings::{AppSettings, AppTheme, ImageFormat};

#[derive(Default)]
pub struct FakeConfigRepository {
    pub settings: RefCell<AppSettings>,
    pub save_count: Cell<usize>,
}

impl FakeConfigRepository {
    pub fn with_settings(settings: AppSettings) -> Self {
        Self {
            settings: RefCell::new(settings),
            save_count: Cell::new(0),
        }
    }
}

impl ConfigRepositoryPort for FakeConfigRepository {
    fn load_or_default(&self) -> AppResult<AppSettings> {
        Ok(self.settings.borrow().clone())
    }

    fn save(&self, settings: &AppSettings) -> AppResult<()> {
        *self.settings.borrow_mut() = settings.clone();
        self.save_count.set(self.save_count.get() + 1);
        Ok(())
    }
}

pub struct FakeSingleInstance {
    pub outcome: SingleInstanceOutcome,
    pub forwarded_actions: RefCell<Vec<AppAction>>,
}

impl FakeSingleInstance {
    pub fn primary() -> Self {
        Self {
            outcome: SingleInstanceOutcome::Primary,
            forwarded_actions: RefCell::new(Vec::new()),
        }
    }

    pub fn already_running() -> Self {
        Self {
            outcome: SingleInstanceOutcome::ForwardedToExisting,
            forwarded_actions: RefCell::new(Vec::new()),
        }
    }
}

impl SingleInstancePort for FakeSingleInstance {
    fn acquire_or_forward(&self, action: AppAction) -> AppResult<SingleInstanceOutcome> {
        if self.outcome == SingleInstanceOutcome::ForwardedToExisting {
            self.forwarded_actions.borrow_mut().push(action);
        }
        Ok(self.outcome)
    }
}

#[derive(Default)]
pub struct FakeAliasRegistry {
    pub registered: Cell<bool>,
}

impl AliasRegistryPort for FakeAliasRegistry {
    fn register_alias(&self) -> AppResult<String> {
        self.registered.set(true);
        Ok("Alias 'ss' registered (fake)".to_string())
    }

    fn unregister_alias(&self) -> AppResult<String> {
        self.registered.set(false);
        Ok("Alias 'ss' unregistered (fake)".to_string())
    }
}

#[derive(Default)]
pub struct FakeMemoryTrimmer {
    pub trim_calls: Cell<usize>,
}

impl MemoryTrimmerPort for FakeMemoryTrimmer {
    fn trim_working_set(&self) {
        self.trim_calls.set(self.trim_calls.get() + 1);
    }
}

pub struct FakeTrayHost {
    pub scripted_events: Vec<AppAction>,
    pub seen_initial_action: RefCell<Option<AppAction>>,
    pub run_count: Cell<usize>,
}

impl FakeTrayHost {
    pub fn with_events(events: Vec<AppAction>) -> Self {
        Self {
            scripted_events: events,
            seen_initial_action: RefCell::new(None),
            run_count: Cell::new(0),
        }
    }
}

impl TrayHostPort for FakeTrayHost {
    fn run_event_loop(
        &self,
        _settings: &AppSettings,
        initial_action: Option<AppAction>,
        on_action: ActionCallback<'_>,
    ) -> AppResult<()> {
        self.run_count.set(self.run_count.get() + 1);
        *self.seen_initial_action.borrow_mut() = initial_action;
        if let Some(init) = initial_action {
            on_action(init);
        }
        for &event in &self.scripted_events {
            on_action(event);
            if event == AppAction::Quit {
                break;
            }
        }
        Ok(())
    }
}

pub struct FakeScreenCapture {
    pub desktop: CapturedDesktop,
    pub capture_calls: Cell<usize>,
}

impl FakeScreenCapture {
    pub fn new(desktop: CapturedDesktop) -> Self {
        Self {
            desktop,
            capture_calls: Cell::new(0),
        }
    }
}

impl ScreenCapturePort for FakeScreenCapture {
    fn capture_virtual_desktop(&self) -> AppResult<CapturedDesktop> {
        self.capture_calls.set(self.capture_calls.get() + 1);
        Ok(self.desktop.clone())
    }
}

#[derive(Default)]
pub struct FakeWindowDetector {
    pub windows: Vec<WindowInfo>,
    pub active: Option<Rect>,
}

impl WindowDetectorPort for FakeWindowDetector {
    fn list_visible_windows(&self) -> AppResult<Vec<WindowInfo>> {
        Ok(self.windows.clone())
    }

    fn active_window_bounds(&self) -> AppResult<Option<Rect>> {
        Ok(self.active)
    }
}

pub struct FakeOverlayUi {
    pub outcome: OverlaySelection,
}

impl FakeOverlayUi {
    pub fn returning(outcome: OverlaySelection) -> Self {
        Self { outcome }
    }
}

impl OverlayUiPort for FakeOverlayUi {
    fn select_region(
        &self,
        _desktop: &CapturedDesktop,
        _windows: &[WindowInfo],
        _instant_copy_on_release: bool,
    ) -> AppResult<OverlaySelection> {
        Ok(self.outcome)
    }
}

#[derive(Default)]
pub struct FakeClipboard {
    pub last_image: Mutex<Option<PixelBuffer>>,
    pub last_png_len: Mutex<usize>,
    pub last_text: Mutex<Option<String>>,
    pub last_files: Mutex<Vec<PathBuf>>,
}

impl ClipboardPort for FakeClipboard {
    fn write_image(&self, image: &PixelBuffer, png_bytes: Option<&[u8]>) -> AppResult<()> {
        *self.last_image.lock().expect("lock") = Some(image.clone());
        *self.last_png_len.lock().expect("lock") = png_bytes.map_or(0, <[u8]>::len);
        Ok(())
    }

    fn read_image(&self) -> AppResult<Option<PixelBuffer>> {
        Ok(self.last_image.lock().expect("lock").clone())
    }

    fn write_text(&self, text: &str) -> AppResult<()> {
        *self.last_text.lock().expect("lock") = Some(text.to_string());
        Ok(())
    }

    fn write_file_paths(&self, paths: &[PathBuf]) -> AppResult<()> {
        *self.last_files.lock().expect("lock") = paths.to_vec();
        Ok(())
    }
}

#[derive(Default)]
pub struct FakeImageEncoder {
    pub encoded_formats: Mutex<Vec<ImageFormat>>,
}

impl ImageEncoderPort for FakeImageEncoder {
    fn encode(&self, image: &PixelBuffer, format: ImageFormat) -> AppResult<Vec<u8>> {
        self.encoded_formats.lock().expect("lock").push(format);
        Ok(vec![
            image.width() as u8,
            image.height() as u8,
            format as u8,
        ])
    }
}

#[derive(Default)]
pub struct FakeStorage {
    pub saved_files: Mutex<Vec<(PathBuf, Vec<u8>)>>,
}

impl StoragePort for FakeStorage {
    fn save_unique(&self, dir: &Path, filename: &str, bytes: &[u8]) -> AppResult<PathBuf> {
        let full = dir.join(filename);
        self.saved_files
            .lock()
            .expect("lock")
            .push((full.clone(), bytes.to_vec()));
        Ok(full)
    }

    fn reserve_unique_path(&self, dir: &Path, filename: &str) -> AppResult<PathBuf> {
        Ok(dir.join(filename))
    }
}

#[derive(Default)]
pub struct FakeVideoRecorder {
    pub cancel: bool,
    pub calls: Cell<usize>,
    pub last_region: RefCell<Option<Rect>>,
}

impl VideoRecorderPort for FakeVideoRecorder {
    fn record_region_interactive(
        &self,
        region: Rect,
        _config: &RecordingConfig,
        output_path: &Path,
    ) -> AppResult<Option<RecordingSummary>> {
        self.calls.set(self.calls.get() + 1);
        *self.last_region.borrow_mut() = Some(region);
        if self.cancel {
            return Ok(None);
        }
        Ok(Some(RecordingSummary {
            output_path: output_path.to_path_buf(),
            region,
            duration_ms: 3200,
            file_bytes: 512_000,
            frames_encoded: 48,
            frames_skipped_static: 48,
        }))
    }
}

#[derive(Default)]
pub struct FakePinWindow {
    pub pinned_images: Mutex<Vec<(u32, u32)>>,
}

impl PinWindowPort for FakePinWindow {
    fn spawn_pin_window(&self, image: PixelBuffer) -> AppResult<()> {
        self.pinned_images
            .lock()
            .expect("lock")
            .push((image.width(), image.height()));
        Ok(())
    }
}

#[derive(Default)]
pub struct FakeOcrEngine {
    pub result: Mutex<Option<OcrRecognition>>,
}

impl OcrEnginePort for FakeOcrEngine {
    fn recognize_text(&self, _image: &PixelBuffer) -> AppResult<OcrRecognition> {
        Ok(self
            .result
            .lock()
            .expect("lock")
            .clone()
            .unwrap_or(OcrRecognition {
                full_text: String::new(),
                words: Vec::new(),
            }))
    }
}

#[derive(Default)]
pub struct FakeQrDecoder {
    pub decoded: Mutex<Vec<String>>,
}

impl QrDecoderPort for FakeQrDecoder {
    fn decode_qr_codes(&self, _image: &PixelBuffer) -> AppResult<Vec<String>> {
        Ok(self.decoded.lock().expect("lock").clone())
    }
}

#[derive(Default)]
pub struct FakeHistoryStore {
    pub entries: Mutex<Vec<HistoryEntry>>,
}

impl HistoryStorePort for FakeHistoryStore {
    fn record_capture(&self, entry: HistoryEntry) -> AppResult<()> {
        self.entries.lock().expect("lock").push(entry);
        Ok(())
    }

    fn list_recent(&self, limit: usize) -> AppResult<Vec<HistoryEntry>> {
        let entries = self.entries.lock().expect("lock");
        Ok(entries.iter().rev().take(limit).cloned().collect())
    }
}

#[derive(Default)]
pub struct FakeScrollCapturer {
    pub frames: Mutex<Vec<PixelBuffer>>,
}

impl ScrollCapturePort for FakeScrollCapturer {
    fn capture_scroll_frames(
        &self,
        _region: Rect,
        _max_frames: usize,
    ) -> AppResult<Vec<PixelBuffer>> {
        Ok(self.frames.lock().expect("lock").clone())
    }
}

#[derive(Default)]
pub struct FakeStitcher;

impl ImageStitcherPort for FakeStitcher {
    fn stitch_vertical(&self, frames: &[PixelBuffer]) -> AppResult<PixelBuffer> {
        frames
            .first()
            .cloned()
            .ok_or_else(|| skyfsnap_application::error::ApplicationError::Capture("empty".into()))
    }
}

#[derive(Default)]
pub struct FakePostActionHook {
    pub invoked: Mutex<Vec<(String, PathBuf)>>,
}

impl PostActionHookPort for FakePostActionHook {
    fn execute_hook(&self, command_template: &str, file_path: &Path) -> AppResult<()> {
        self.invoked
            .lock()
            .expect("lock")
            .push((command_template.to_string(), file_path.to_path_buf()));
        Ok(())
    }
}

#[derive(Default)]
pub struct FakePreviewToast {
    pub shown_count: Cell<usize>,
    pub last_dimensions: Cell<Option<(u32, u32)>>,
    pub click_save_immediately: bool,
}

impl PreviewToastPort for FakePreviewToast {
    fn show_capture_preview(
        &self,
        image: &PixelBuffer,
        _copied_to_clipboard: bool,
        _saved_path: Option<PathBuf>,
        on_save: Box<dyn FnOnce() -> AppResult<PathBuf> + Send + 'static>,
        _on_copy: Box<dyn FnOnce() -> AppResult<()> + Send + 'static>,
    ) {
        self.shown_count.set(self.shown_count.get() + 1);
        self.last_dimensions
            .set(Some((image.width(), image.height())));
        if self.click_save_immediately {
            let _ = on_save();
        }
    }
}

#[derive(Default)]
pub struct FakeBeautifier {
    pub apply_calls: Mutex<usize>,
}

impl ImageBeautifierPort for FakeBeautifier {
    fn apply_beautifier(
        &self,
        image: &PixelBuffer,
        _config: &BeautifierConfig,
    ) -> AppResult<PixelBuffer> {
        *self.apply_calls.lock().expect("lock") += 1;
        Ok(image.clone())
    }
}

#[derive(Default)]
pub struct FakePreviewEditor {
    pub opened_count: Cell<usize>,
    pub last_dimensions: Cell<Option<(u32, u32)>>,
    pub trigger_save_on_open: bool,
    pub trigger_copy_on_open: bool,
}

impl PreviewEditorPort for FakePreviewEditor {
    fn open_preview_editor(
        &self,
        base_image: PixelBuffer,
        beautifier: BeautifierConfig,
        _theme: AppTheme,
        _copied_initial: bool,
        _saved_path: Option<PathBuf>,
        on_copy_rendered: CopyRenderedCallback,
        on_save_rendered: SaveRenderedCallback,
        _hooks: EditorHooks,
    ) {
        self.opened_count.set(self.opened_count.get() + 1);
        self.last_dimensions
            .set(Some((base_image.width(), base_image.height())));
        if self.trigger_copy_on_open {
            let _ = on_copy_rendered(&base_image, beautifier);
        }
        if self.trigger_save_on_open {
            let _ = on_save_rendered(&base_image, beautifier);
        }
    }
}

#[derive(Default)]
pub struct FakeStartupPort {
    pub enabled: Cell<bool>,
    pub calls: Cell<usize>,
}

impl StartupPort for FakeStartupPort {
    fn is_launch_at_login_enabled(&self) -> AppResult<bool> {
        Ok(self.enabled.get())
    }

    fn set_launch_at_login(&self, enabled: bool) -> AppResult<()> {
        self.enabled.set(enabled);
        self.calls.set(self.calls.get() + 1);
        Ok(())
    }
}

#[derive(Default)]
pub struct FakeSettingsWindow {
    pub opened_count: Cell<usize>,
}

impl SettingsWindowPort for FakeSettingsWindow {
    fn open_settings(&self, _current: AppSettings, _callbacks: SettingsCallbacks) {
        self.opened_count.set(self.opened_count.get() + 1);
    }
}

pub struct FakeClock {
    pub now: LocalTimestamp,
}

impl Default for FakeClock {
    fn default() -> Self {
        Self {
            now: LocalTimestamp {
                year: 2026,
                month: 12,
                day: 23,
                hour: 1,
                minute: 20,
                second: 45,
            },
        }
    }
}

impl ClockPort for FakeClock {
    fn now_local(&self) -> LocalTimestamp {
        self.now
    }
}
