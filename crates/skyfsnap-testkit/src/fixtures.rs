//! Reusable domain fixture builders for tests.

use std::path::PathBuf;

use skyfsnap_domain::action::AppAction;
use skyfsnap_domain::beautifier::BeautifierConfig;
use skyfsnap_domain::geometry::Rect;
use skyfsnap_domain::hotkey::{HotkeyBinding, KeyCode, Modifiers};
use skyfsnap_domain::image::{CapturedDesktop, PixelBuffer};
use skyfsnap_domain::recording::RecordingConfig;
use skyfsnap_domain::settings::{AppSettings, AppTheme, FilenameTemplate, ImageFormat};

pub fn sample_pixel_buffer(width: u32, height: u32) -> PixelBuffer {
    let mut data = vec![0u8; (width * height * 4) as usize];
    for px in data.as_chunks_mut::<4>().0 {
        px[0] = 200;
        px[1] = 150;
        px[2] = 100;
        px[3] = 255;
    }
    PixelBuffer::from_bgra(width, height, width * 4, data).expect("sample buffer")
}

pub fn sample_desktop() -> CapturedDesktop {
    CapturedDesktop {
        bounds: Rect::new(0, 0, 800, 600),
        image: sample_pixel_buffer(800, 600),
    }
}

pub fn sample_settings() -> AppSettings {
    AppSettings {
        save_dir: PathBuf::from("test_captures"),
        filename_template: FilenameTemplate::default(),
        default_format: ImageFormat::Webp,
        auto_copy_clipboard: true,
        auto_save: true,
        instant_copy_on_release: true,
        open_editor_after_capture: true,
        show_preview_toast: false,
        launch_at_login: false,
        check_updates: true,
        theme: AppTheme::Light,
        language: skyfsnap_domain::i18n::LanguageChoice::Vietnamese,
        beautifier: BeautifierConfig::default(),
        recording: RecordingConfig::default(),
        post_action_command: String::new(),
        hotkeys: vec![
            HotkeyBinding::new(
                1,
                AppAction::CaptureRegion,
                Modifiers::ALT,
                KeyCode::Letter('A'),
            ),
            HotkeyBinding::new(
                2,
                AppAction::RecordRegion,
                Modifiers::CTRL.union(Modifiers::SHIFT),
                KeyCode::Letter('R'),
            ),
        ],
    }
}
