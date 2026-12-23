//! Use Case: Interactive region capture, fullscreen capture, active window capture,
//! last-region re-capture, Showcase Background Beautifier, instant clipboard copy,
//! Preview & Annotation Editor launch, floating toast, color picker, and auto-save.

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::Arc;

use skyfsnap_domain::beautifier::BeautifierConfig;
use skyfsnap_domain::color::ColorRgba;
use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::image::{OverlaySelection, PixelBuffer};
use skyfsnap_domain::settings::{AppSettings, ImageFormat};

use crate::error::{AppResult, ApplicationError};
use crate::ports::capture::{
    ClipboardPort, ClockPort, CopyRenderedCallback, EditorHooks, ImageBeautifierPort,
    ImageEncoderPort, OverlayUiPort, PreviewEditorPort, PreviewToastPort, SaveRenderedCallback,
    ScreenCapturePort, StoragePort, WindowDetectorPort,
};
use crate::ports::system::MemoryTrimmerPort;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureOutcome {
    /// Image captured and copied to clipboard (and optionally auto-saved to disk).
    Captured {
        region: Rect,
        copied_to_clipboard: bool,
        saved_path: Option<PathBuf>,
    },
    /// User picked a pixel color (`C`) and copied `#RRGGBB` to clipboard.
    CopiedColor { color: ColorRgba, hex: String },
    /// User chose Video Recording mode right from the unified PrintScreen bar.
    DelegatedRecordRegion(Rect),
    /// User chose Scrolling Capture mode right from the unified PrintScreen bar.
    DelegatedScrollRegion(Rect),
    /// User chose OCR / QR mode right from the unified PrintScreen bar.
    DelegatedOcrRegion { image: PixelBuffer, region: Rect },
    /// User clicked Pin Clipboard right from the unified PrintScreen bar.
    DelegatedPinClipboard,
    /// User clicked Settings right from the unified PrintScreen bar.
    DelegatedOpenSettings,
    /// User cancelled selection (`Esc` / right-click).
    Cancelled,
}

pub struct CaptureRegionUseCase<'a, Cap, Win, Ui, Clip, Enc, Beau, Store, Clk, Toast, Editor, Mem>
where
    Cap: ScreenCapturePort,
    Win: WindowDetectorPort,
    Ui: OverlayUiPort,
    Clip: ClipboardPort + Send + Sync + 'static,
    Enc: ImageEncoderPort + Send + Sync + 'static,
    Beau: ImageBeautifierPort + Send + Sync + 'static,
    Store: StoragePort + Send + Sync + 'static,
    Clk: ClockPort + Send + Sync + 'static,
    Toast: PreviewToastPort,
    Editor: PreviewEditorPort,
    Mem: MemoryTrimmerPort,
{
    capturer: &'a Cap,
    window_detector: &'a Win,
    overlay: &'a Ui,
    clipboard: Arc<Clip>,
    encoder: Arc<Enc>,
    beautifier: Arc<Beau>,
    storage: Arc<Store>,
    clock: Arc<Clk>,
    toast: &'a Toast,
    editor: &'a Editor,
    memory_trimmer: &'a Mem,
    last_region: Cell<Option<Rect>>,
}

impl<'a, Cap, Win, Ui, Clip, Enc, Beau, Store, Clk, Toast, Editor, Mem>
    CaptureRegionUseCase<'a, Cap, Win, Ui, Clip, Enc, Beau, Store, Clk, Toast, Editor, Mem>
where
    Cap: ScreenCapturePort,
    Win: WindowDetectorPort,
    Ui: OverlayUiPort,
    Clip: ClipboardPort + Send + Sync + 'static,
    Enc: ImageEncoderPort + Send + Sync + 'static,
    Beau: ImageBeautifierPort + Send + Sync + 'static,
    Store: StoragePort + Send + Sync + 'static,
    Clk: ClockPort + Send + Sync + 'static,
    Toast: PreviewToastPort,
    Editor: PreviewEditorPort,
    Mem: MemoryTrimmerPort,
{
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        capturer: &'a Cap,
        window_detector: &'a Win,
        overlay: &'a Ui,
        clipboard: Arc<Clip>,
        encoder: Arc<Enc>,
        beautifier: Arc<Beau>,
        storage: Arc<Store>,
        clock: Arc<Clk>,
        toast: &'a Toast,
        editor: &'a Editor,
        memory_trimmer: &'a Mem,
    ) -> Self {
        Self {
            capturer,
            window_detector,
            overlay,
            clipboard,
            encoder,
            beautifier,
            storage,
            clock,
            toast,
            editor,
            memory_trimmer,
            last_region: Cell::new(None),
        }
    }

    pub fn last_region(&self) -> Option<Rect> {
        self.last_region.get()
    }

    pub fn execute_interactive(&self, settings: &AppSettings) -> AppResult<CaptureOutcome> {
        self.execute_interactive_with_hooks(settings, EditorHooks::default())
    }

    pub fn execute_interactive_with_hooks(
        &self,
        settings: &AppSettings,
        hooks: EditorHooks,
    ) -> AppResult<CaptureOutcome> {
        let outcome = self.run_interactive_inner(settings, hooks);
        self.memory_trimmer.trim_working_set();
        outcome
    }

    pub fn execute_fullscreen(&self, settings: &AppSettings) -> AppResult<CaptureOutcome> {
        self.execute_fullscreen_with_hooks(settings, EditorHooks::default())
    }

    pub fn execute_fullscreen_with_hooks(
        &self,
        settings: &AppSettings,
        hooks: EditorHooks,
    ) -> AppResult<CaptureOutcome> {
        let outcome = (|| {
            let desktop = self.capturer.capture_virtual_desktop()?;
            let region = desktop.bounds;
            self.deliver_image(
                desktop.image,
                region,
                settings,
                settings.auto_copy_clipboard,
                settings.auto_save,
                hooks,
            )
        })();
        self.memory_trimmer.trim_working_set();
        outcome
    }

    /// Deliver an already-composed image (e.g. from Scrolling Capture) through the exact same
    /// Beautifier, Clipboard, Save, Preview Editor, and History pipeline.
    pub fn deliver_external_image(
        &self,
        image: PixelBuffer,
        region: Rect,
        settings: &AppSettings,
        hooks: EditorHooks,
    ) -> AppResult<CaptureOutcome> {
        let outcome = self.deliver_image(
            image,
            region,
            settings,
            settings.auto_copy_clipboard,
            settings.auto_save,
            hooks,
        );
        self.memory_trimmer.trim_working_set();
        outcome
    }

    pub fn execute_active_window(&self, settings: &AppSettings) -> AppResult<CaptureOutcome> {
        self.execute_active_window_with_hooks(settings, EditorHooks::default())
    }

    pub fn execute_active_window_with_hooks(
        &self,
        settings: &AppSettings,
        hooks: EditorHooks,
    ) -> AppResult<CaptureOutcome> {
        let outcome = (|| {
            let desktop = self.capturer.capture_virtual_desktop()?;
            let region = self
                .window_detector
                .active_window_bounds()?
                .unwrap_or(desktop.bounds);
            let cropped = desktop.crop_screen_rect(region)?;
            self.last_region.set(Some(region));
            self.deliver_image(
                cropped,
                region,
                settings,
                settings.auto_copy_clipboard,
                settings.auto_save,
                hooks,
            )
        })();
        self.memory_trimmer.trim_working_set();
        outcome
    }

    pub fn execute_last_region(&self, settings: &AppSettings) -> AppResult<CaptureOutcome> {
        self.execute_last_region_with_hooks(settings, EditorHooks::default())
    }

    pub fn execute_last_region_with_hooks(
        &self,
        settings: &AppSettings,
        hooks: EditorHooks,
    ) -> AppResult<CaptureOutcome> {
        let region = self
            .last_region
            .get()
            .ok_or(ApplicationError::NoLastRegion)?;
        let outcome = (|| {
            let desktop = self.capturer.capture_virtual_desktop()?;
            let cropped = desktop.crop_screen_rect(region)?;
            self.deliver_image(
                cropped,
                region,
                settings,
                settings.auto_copy_clipboard,
                settings.auto_save,
                hooks,
            )
        })();
        self.memory_trimmer.trim_working_set();
        outcome
    }

    fn run_interactive_inner(
        &self,
        settings: &AppSettings,
        hooks: EditorHooks,
    ) -> AppResult<CaptureOutcome> {
        let desktop = self.capturer.capture_virtual_desktop()?;
        let windows = self
            .window_detector
            .list_visible_windows()
            .unwrap_or_default();

        let selection =
            self.overlay
                .select_region(&desktop, &windows, settings.instant_copy_on_release)?;

        match selection {
            OverlaySelection::Cancelled => Ok(CaptureOutcome::Cancelled),
            OverlaySelection::CopyColor(color) => {
                let hex = color.to_hex_rgb();
                self.clipboard.write_text(&hex)?;
                Ok(CaptureOutcome::CopiedColor { color, hex })
            }
            OverlaySelection::RecordRegion(rect) => Ok(CaptureOutcome::DelegatedRecordRegion(rect)),
            OverlaySelection::ScrollRegion(rect) => Ok(CaptureOutcome::DelegatedScrollRegion(rect)),
            OverlaySelection::OcrRegion(rect) => {
                let cropped = desktop.crop_screen_rect(rect)?;
                Ok(CaptureOutcome::DelegatedOcrRegion {
                    image: cropped,
                    region: rect,
                })
            }
            OverlaySelection::PinClipboard => Ok(CaptureOutcome::DelegatedPinClipboard),
            OverlaySelection::OpenSettings => Ok(CaptureOutcome::DelegatedOpenSettings),
            OverlaySelection::CopyRegion(rect) => {
                let cropped = desktop.crop_screen_rect(rect)?;
                self.last_region.set(Some(rect));
                self.deliver_image(cropped, rect, settings, true, settings.auto_save, hooks)
            }
            OverlaySelection::SaveRegion(rect) => {
                let cropped = desktop.crop_screen_rect(rect)?;
                self.last_region.set(Some(rect));
                self.deliver_image(
                    cropped,
                    rect,
                    settings,
                    settings.auto_copy_clipboard,
                    true,
                    hooks,
                )
            }
        }
    }

    fn deliver_image(
        &self,
        image: PixelBuffer,
        region: Rect,
        settings: &AppSettings,
        copy_clipboard: bool,
        save_file: bool,
        hooks: EditorHooks,
    ) -> AppResult<CaptureOutcome> {
        let initial_export = if settings.beautifier.enabled || settings.beautifier.corner_radius > 0
        {
            self.beautifier
                .apply_beautifier(&image, &settings.beautifier)?
        } else {
            image.clone()
        };

        let mut png_cache: Option<Vec<u8>> = None;

        if copy_clipboard {
            let png = self.encoder.encode(&initial_export, ImageFormat::Png)?;
            self.clipboard.write_image(&initial_export, Some(&png))?;
            png_cache = Some(png);
        }

        let saved_path = if save_file {
            let encoded = if settings.default_format == ImageFormat::Png {
                match png_cache.as_ref() {
                    Some(bytes) => bytes.clone(),
                    None => self.encoder.encode(&initial_export, ImageFormat::Png)?,
                }
            } else {
                self.encoder
                    .encode(&initial_export, settings.default_format)?
            };
            let now = self.clock.now_local();
            let filename = settings.filename_template.render(
                now.year,
                now.month,
                now.day,
                now.hour,
                now.minute,
                now.second,
                settings.default_format,
            );
            let path = self
                .storage
                .save_unique(&settings.save_dir, &filename, &encoded)?;
            (hooks.on_file_saved)(&path, initial_export.width(), initial_export.height());
            Some(path)
        } else {
            None
        };

        if settings.open_editor_after_capture {
            let clip = Arc::clone(&self.clipboard);
            let enc_copy = Arc::clone(&self.encoder);
            let beau_copy = Arc::clone(&self.beautifier);
            let on_copy: CopyRenderedCallback =
                Arc::new(move |rendered: &PixelBuffer, cfg: BeautifierConfig| {
                    let final_img = if cfg.enabled || cfg.corner_radius > 0 {
                        beau_copy.apply_beautifier(rendered, &cfg)?
                    } else {
                        rendered.clone()
                    };
                    let png = enc_copy.encode(&final_img, ImageFormat::Png)?;
                    clip.write_image(&final_img, Some(&png))
                });

            let enc_save = Arc::clone(&self.encoder);
            let beau_save = Arc::clone(&self.beautifier);
            let store = Arc::clone(&self.storage);
            let clk = Arc::clone(&self.clock);
            let save_dir = settings.save_dir.clone();
            let template = settings.filename_template.clone();
            let fmt = settings.default_format;
            let on_saved_cb = Arc::clone(&hooks.on_file_saved);
            let on_save: SaveRenderedCallback =
                Arc::new(move |rendered: &PixelBuffer, cfg: BeautifierConfig| {
                    let final_img = if cfg.enabled || cfg.corner_radius > 0 {
                        beau_save.apply_beautifier(rendered, &cfg)?
                    } else {
                        rendered.clone()
                    };
                    let bytes = enc_save.encode(&final_img, fmt)?;
                    let now = clk.now_local();
                    let name = template.render(
                        now.year, now.month, now.day, now.hour, now.minute, now.second, fmt,
                    );
                    let p = store.save_unique(&save_dir, &name, &bytes)?;
                    (on_saved_cb)(&p, final_img.width(), final_img.height());
                    Ok(p)
                });

            self.editor.open_preview_editor(
                image,
                settings.beautifier,
                settings.theme,
                copy_clipboard,
                saved_path.clone(),
                on_copy,
                on_save,
                hooks,
            );
        } else if settings.show_preview_toast {
            let img_for_save = initial_export.clone();
            let img_for_copy = initial_export.clone();
            let enc_save = Arc::clone(&self.encoder);
            let store_save = Arc::clone(&self.storage);
            let clk_save = Arc::clone(&self.clock);
            let save_dir = settings.save_dir.clone();
            let template = settings.filename_template.clone();
            let fmt = settings.default_format;

            let clip_copy = Arc::clone(&self.clipboard);
            let enc_copy = Arc::clone(&self.encoder);
            let cached_png_for_copy = png_cache;

            self.toast.show_capture_preview(
                &initial_export,
                copy_clipboard,
                saved_path.clone(),
                Box::new(move || {
                    let bytes = enc_save.encode(&img_for_save, fmt)?;
                    let now = clk_save.now_local();
                    let name = template.render(
                        now.year, now.month, now.day, now.hour, now.minute, now.second, fmt,
                    );
                    store_save.save_unique(&save_dir, &name, &bytes)
                }),
                Box::new(move || {
                    let png = match cached_png_for_copy {
                        Some(bytes) => bytes,
                        None => enc_copy.encode(&img_for_copy, ImageFormat::Png)?,
                    };
                    clip_copy.write_image(&img_for_copy, Some(&png))
                }),
            );
        }

        Ok(CaptureOutcome::Captured {
            region,
            copied_to_clipboard: copy_clipboard,
            saved_path,
        })
    }
}
