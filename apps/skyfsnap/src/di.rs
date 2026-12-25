//! Composition Root: wires concrete OS infrastructure & adapters into application use cases.

#[cfg(windows)]
use std::path::Path;
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use skyfsnap_adapters::beautifier::PureRustImageBeautifier;
use skyfsnap_adapters::clock::SystemClockAdapter;
use skyfsnap_adapters::config_ini::IniConfigRepository;
use skyfsnap_adapters::fs_storage::FsStorageAdapter;
use skyfsnap_adapters::gif_codec::PureRustGifEncoder;
#[cfg(windows)]
use skyfsnap_adapters::history_store::JsonlHistoryStore;
use skyfsnap_adapters::image_codec::PureRustImageEncoder;
#[cfg(windows)]
use skyfsnap_adapters::post_hook::ShellPostActionHook;
use skyfsnap_adapters::qr_decoder::PureRustQrDecoder;
use skyfsnap_adapters::stitcher::PureRustScrollStitcher;
use skyfsnap_application::error::AppResult;
#[cfg(windows)]
use skyfsnap_application::error::ApplicationError;
use skyfsnap_application::ports::capture::EditorHooks;
#[cfg(windows)]
use skyfsnap_application::ports::capture::{ClipboardPort, ClockPort};
use skyfsnap_application::ports::system::{
    AliasRegistryPort, SettingsCallbacks, SettingsWindowPort,
};
#[cfg(windows)]
use skyfsnap_application::ports::utilities::{
    HistoryEntry, HistoryStorePort, OcrEnginePort, PinWindowPort, PostActionHookPort, QrDecoderPort,
};
use skyfsnap_application::use_cases::bootstrap::{BootstrapOutcome, BootstrapUseCase};
#[cfg(windows)]
use skyfsnap_application::use_cases::capture_region::CaptureOutcome;
use skyfsnap_application::use_cases::capture_region::CaptureRegionUseCase;
use skyfsnap_application::use_cases::manage_settings::ManageSettingsUseCase;
use skyfsnap_application::use_cases::pin_image::PinImageUseCase;
#[cfg(windows)]
use skyfsnap_application::use_cases::record_video::RecordOutcome;
use skyfsnap_application::use_cases::record_video::RecordVideoUseCase;
#[cfg(windows)]
use skyfsnap_application::use_cases::run_ocr::OcrRegionOutcome;
use skyfsnap_application::use_cases::run_ocr::RunOcrUseCase;
use skyfsnap_application::use_cases::scroll_capture::{ScrollCaptureOutcome, ScrollCaptureUseCase};
use skyfsnap_domain::action::{AppAction, LaunchCommand};
#[cfg(windows)]
use skyfsnap_domain::i18n::{set_system_is_vietnamese, tr, use_language};
#[cfg(windows)]
use skyfsnap_domain::pii::detect_sensitive_regions;
#[cfg(windows)]
use skyfsnap_domain::settings::AppSettings;
#[cfg(windows)]
use skyfsnap_domain::tf;

#[cfg(windows)]
pub fn run(command: LaunchCommand) -> AppResult<BootstrapOutcome> {
    use skyfsnap_infra_win::alias_registry::Win32AliasRegistry;
    use skyfsnap_infra_win::capture_dxgi::Win32ScreenCapturer;
    use skyfsnap_infra_win::clipboard::Win32ClipboardAdapter;
    use skyfsnap_infra_win::editor_d2d::Win32PreviewEditor;
    use skyfsnap_infra_win::memory::Win32MemoryTrimmer;
    use skyfsnap_infra_win::ocr_winrt::WinRtOcrAdapter;
    use skyfsnap_infra_win::overlay_d2d::Win32OverlayHost;
    use skyfsnap_infra_win::pin_window::Win32PinWindow;
    use skyfsnap_infra_win::recorder_mf::Win32MediaFoundationRecorder;
    use skyfsnap_infra_win::scroll_win::Win32ScrollCapturer;
    use skyfsnap_infra_win::settings_d2d::Win32SettingsWindow;
    use skyfsnap_infra_win::single_instance::{Win32SingleInstance, DEFAULT_WINDOW_CLASS};
    use skyfsnap_infra_win::startup_registry::Win32StartupManager;
    use skyfsnap_infra_win::toast_window::{show_status_toast, Win32PreviewToast};
    use skyfsnap_infra_win::tray_hotkey::Win32TrayHost;
    use skyfsnap_infra_win::window_detect::Win32WindowDetector;

    let config_repo = Arc::new(IniConfigRepository::new(IniConfigRepository::default_path()));
    let single_instance = Win32SingleInstance::new();
    let alias_registry = Arc::new(Win32AliasRegistry::new());
    let startup_mgr = Arc::new(Win32StartupManager::new());
    let tray_host = Win32TrayHost::new();
    let memory_trimmer = Win32MemoryTrimmer::new();
    let settings_window = Win32SettingsWindow::new();

    let capturer = Win32ScreenCapturer::new();
    let window_detector = Win32WindowDetector::new();
    let overlay = Win32OverlayHost::new();
    let clipboard = Arc::new(Win32ClipboardAdapter::new());
    let encoder = Arc::new(PureRustImageEncoder::new());
    let gif_encoder = Arc::new(PureRustGifEncoder::new());
    let recorder = Win32MediaFoundationRecorder::new(gif_encoder);
    let beautifier = Arc::new(PureRustImageBeautifier::new());
    let storage = Arc::new(FsStorageAdapter::new());
    let clock = Arc::new(SystemClockAdapter::new());
    let toast = Win32PreviewToast::new();
    let editor = Win32PreviewEditor::new();
    let pin_window = Arc::new(Win32PinWindow::new());
    let ocr_engine = Arc::new(WinRtOcrAdapter::new());
    let qr_decoder = Arc::new(PureRustQrDecoder::new());
    let history_store = Arc::new(JsonlHistoryStore::new(
        JsonlHistoryStore::default_path(),
        15,
    ));
    let scroll_capturer = Win32ScrollCapturer::new();
    let scroll_stitcher = PureRustScrollStitcher::new();
    let post_hook = Arc::new(ShellPostActionHook::new());

    let initial_settings = ManageSettingsUseCase::new(config_repo.as_ref(), startup_mgr.as_ref())
        .load()
        .unwrap_or_default();
    set_system_is_vietnamese(skyfsnap_infra_win::system_language_is_vietnamese());
    use_language(initial_settings.language);
    let live_settings = Arc::new(RwLock::new(initial_settings));

    let capture_uc = CaptureRegionUseCase::new(
        &capturer,
        &window_detector,
        &overlay,
        Arc::clone(&clipboard),
        encoder,
        beautifier,
        Arc::clone(&storage),
        Arc::clone(&clock),
        &toast,
        &editor,
        &memory_trimmer,
    );

    let record_uc = RecordVideoUseCase::new(
        &capturer,
        &window_detector,
        &overlay,
        &recorder,
        clipboard.as_ref(),
        storage.as_ref(),
        clock.as_ref(),
        &memory_trimmer,
    );

    let pin_uc = PinImageUseCase::new(clipboard.as_ref(), pin_window.as_ref(), &memory_trimmer);
    let ocr_uc = RunOcrUseCase::new(
        &capturer,
        &window_detector,
        &overlay,
        ocr_engine.as_ref(),
        qr_decoder.as_ref(),
        clipboard.as_ref(),
        &memory_trimmer,
    );
    let scroll_uc = ScrollCaptureUseCase::new(
        &capturer,
        &window_detector,
        &overlay,
        &scroll_capturer,
        &scroll_stitcher,
        &memory_trimmer,
    );

    let bootstrap = BootstrapUseCase::new(
        config_repo.as_ref(),
        &single_instance,
        alias_registry.as_ref(),
        &tray_host,
        &memory_trimmer,
    );

    let build_editor_hooks = {
        let pin_ref = Arc::clone(&pin_window);
        let ocr_ref = Arc::clone(&ocr_engine);
        let qr_ref = Arc::clone(&qr_decoder);
        let clip_ref = Arc::clone(&clipboard);
        let hist_ref = Arc::clone(&history_store);
        let clk_ref = Arc::clone(&clock);
        let hook_ref = Arc::clone(&post_hook);
        let live_ref = Arc::clone(&live_settings);

        move || -> EditorHooks {
            let pin_cb = Arc::clone(&pin_ref);
            let ocr_cb = Arc::clone(&ocr_ref);
            let qr_cb = Arc::clone(&qr_ref);
            let clip_cb = Arc::clone(&clip_ref);
            let hist_cb = Arc::clone(&hist_ref);
            let clk_cb = Arc::clone(&clk_ref);
            let hook_cb = Arc::clone(&hook_ref);
            let live_cb = Arc::clone(&live_ref);

            EditorHooks {
                on_open_settings: Arc::new(|| {
                    let _ = Win32SingleInstance::post_action_to_window(
                        DEFAULT_WINDOW_CLASS,
                        AppAction::OpenSettings,
                    );
                }),
                on_trigger_action: Arc::new(|act: AppAction| {
                    let _ = Win32SingleInstance::post_action_to_window(DEFAULT_WINDOW_CLASS, act);
                }),
                on_pin_image: Arc::new(move |img| pin_cb.spawn_pin_window(img)),
                on_smart_redact: Arc::new(move |img| {
                    let rec = ocr_cb.recognize_text(img)?;
                    let regions = detect_sensitive_regions(&rec.words, img.width(), img.height());
                    Ok(regions.into_iter().map(|r| r.bounds).collect())
                }),
                on_scan_qr: Arc::new(move |img| {
                    let codes = qr_cb.decode_qr_codes(img)?;
                    if let Some(first) = codes.first() {
                        let _ = clip_cb.write_text(first);
                    }
                    Ok(codes)
                }),
                on_file_saved: Arc::new(move |path: &Path, w: u32, h: u32| {
                    let now = clk_cb.now_local();
                    let ts = format!(
                        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
                        now.year, now.month, now.day, now.hour, now.minute, now.second
                    );
                    let _ = hist_cb.record_capture(HistoryEntry {
                        timestamp: ts,
                        width: w,
                        height: h,
                        file_path: path.to_path_buf(),
                        kind: "image".to_string(),
                    });
                    if let Ok(guard) = live_cb.read() {
                        if !guard.post_action_command.trim().is_empty() {
                            let _ = hook_cb.execute_hook(&guard.post_action_command, path);
                        }
                    }
                }),
            }
        }
    };

    watch_for_updates(Arc::clone(&live_settings));

    let busy = AtomicBool::new(false);
    bootstrap.execute_with_dispatcher(command, &mut |action, _boot_settings| {
        if action == AppAction::OpenSettings {
            let current = live_settings.read().map(|g| g.clone()).unwrap_or_default();

            let repo_save = Arc::clone(&config_repo);
            let startup_save = Arc::clone(&startup_mgr);
            let live_save = Arc::clone(&live_settings);
            let on_save_settings = Arc::new(move |updated: AppSettings| {
                let uc = ManageSettingsUseCase::new(repo_save.as_ref(), startup_save.as_ref());
                updated.validate()?;
                let previous = live_save
                    .read()
                    .map(|g| g.hotkeys.clone())
                    .unwrap_or_default();
                let hotkeys_changed = previous != updated.hotkeys;
                if hotkeys_changed {
                    let failed =
                        Win32TrayHost::reload_hotkeys(DEFAULT_WINDOW_CLASS, &updated.hotkeys)?;
                    // Only a chord the user just picked blocks saving, not one that was already taken.
                    if let Some(hk) = failed.iter().find(|hk| !previous.contains(hk)) {
                        let _ = Win32TrayHost::reload_hotkeys(DEFAULT_WINDOW_CLASS, &previous);
                        return Err(ApplicationError::TrayHost(tf!(
                            "{} đang bị ứng dụng khác dùng",
                            "{} is used by another app",
                            hk.format()
                        )));
                    }
                }
                let saved = match uc.update(updated) {
                    Ok(saved) => saved,
                    Err(e) => {
                        if hotkeys_changed {
                            let _ = Win32TrayHost::reload_hotkeys(DEFAULT_WINDOW_CLASS, &previous);
                        }
                        return Err(e);
                    }
                };
                use_language(saved.language);
                if let Ok(mut guard) = live_save.write() {
                    *guard = saved.clone();
                }
                Ok(saved)
            });

            let alias_reg = Arc::clone(&alias_registry);
            let on_register_alias = Arc::new(move || alias_reg.register_alias());

            let alias_unreg = Arc::clone(&alias_registry);
            let on_unregister_alias = Arc::new(move || alias_unreg.unregister_alias());

            let on_trigger_action = Arc::new(|act: AppAction| {
                let _ = Win32SingleInstance::post_action_to_window(DEFAULT_WINDOW_CLASS, act);
            });

            settings_window.open_settings(
                current,
                SettingsCallbacks {
                    on_save_settings,
                    on_register_alias,
                    on_unregister_alias,
                    on_trigger_action,
                },
            );
            return;
        }

        if action == AppAction::CheckUpdates {
            check_updates_now();
            return;
        }

        if busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let current_settings = live_settings.read().map(|g| g.clone()).unwrap_or_default();

        match action {
            AppAction::CaptureRegion => {
                match capture_uc
                    .execute_interactive_with_hooks(&current_settings, build_editor_hooks())
                {
                    Ok(CaptureOutcome::DelegatedRecordRegion(rect)) => {
                        match record_uc.execute_for_region(rect, &current_settings) {
                            Ok(RecordOutcome::Recorded {
                                summary,
                                copied_file_to_clipboard,
                            }) => {
                                handle_recorded_video(
                                    &summary,
                                    copied_file_to_clipboard,
                                    &current_settings,
                                    clock.as_ref(),
                                    history_store.as_ref(),
                                    post_hook.as_ref(),
                                );
                            }
                            Ok(RecordOutcome::Cancelled) => {}
                            Err(e) => show_status_toast(
                                tr("Lỗi quay video", "Couldn't record video"),
                                &e.to_string(),
                                None,
                            ),
                        }
                    }
                    Ok(CaptureOutcome::DelegatedScrollRegion(rect)) => {
                        match scroll_uc.execute_for_region(rect, 20) {
                            Ok(ScrollCaptureOutcome::Stitched { image, region, .. }) => {
                                report_capture_error(capture_uc.deliver_external_image(
                                    image,
                                    region,
                                    &current_settings,
                                    build_editor_hooks(),
                                ));
                            }
                            Ok(ScrollCaptureOutcome::Cancelled) => {}
                            Err(e) => show_status_toast(
                                tr("Lỗi chụp cuộn trang", "Couldn't capture the scrolling page"),
                                &e.to_string(),
                                None,
                            ),
                        }
                    }
                    Ok(CaptureOutcome::DelegatedOcrRegion { image, .. }) => {
                        handle_ocr_result(ocr_uc.execute_for_image(&image));
                    }
                    Ok(CaptureOutcome::DelegatedPinClipboard) => {
                        handle_pin_result(pin_uc.pin_from_clipboard());
                    }
                    Ok(CaptureOutcome::DelegatedOpenSettings) => {
                        let _ = Win32SingleInstance::post_action_to_window(
                            DEFAULT_WINDOW_CLASS,
                            AppAction::OpenSettings,
                        );
                    }
                    Err(e) => report_capture_error(Err(e)),
                    Ok(_) => {}
                }
            }
            AppAction::CaptureFullscreen => {
                report_capture_error(
                    capture_uc
                        .execute_fullscreen_with_hooks(&current_settings, build_editor_hooks()),
                );
            }
            AppAction::CaptureActiveWindow => {
                report_capture_error(
                    capture_uc
                        .execute_active_window_with_hooks(&current_settings, build_editor_hooks()),
                );
            }
            AppAction::CaptureLastRegion => {
                report_capture_error(
                    capture_uc
                        .execute_last_region_with_hooks(&current_settings, build_editor_hooks()),
                );
            }
            AppAction::RecordRegion => match record_uc.execute_interactive(&current_settings) {
                Ok(RecordOutcome::Recorded {
                    summary,
                    copied_file_to_clipboard,
                }) => {
                    handle_recorded_video(
                        &summary,
                        copied_file_to_clipboard,
                        &current_settings,
                        clock.as_ref(),
                        history_store.as_ref(),
                        post_hook.as_ref(),
                    );
                }
                Ok(RecordOutcome::Cancelled) => {}
                Err(e) => {
                    show_status_toast(
                        tr("Lỗi quay video", "Couldn't record video"),
                        &e.to_string(),
                        None,
                    );
                }
            },
            AppAction::PinClipboard => handle_pin_result(pin_uc.pin_from_clipboard()),
            AppAction::OcrRegion => handle_ocr_result(ocr_uc.execute_interactive()),
            AppAction::CaptureScrolling => match scroll_uc.execute_interactive(20) {
                Ok(ScrollCaptureOutcome::Stitched {
                    image,
                    region,
                    frames_captured: _,
                }) => {
                    report_capture_error(capture_uc.deliver_external_image(
                        image,
                        region,
                        &current_settings,
                        build_editor_hooks(),
                    ));
                }
                Ok(ScrollCaptureOutcome::Cancelled) => {}
                Err(e) => {
                    show_status_toast(
                        tr("Lỗi chụp cuộn trang", "Couldn't capture the scrolling page"),
                        &e.to_string(),
                        None,
                    );
                }
            },
            _ => {}
        }
        busy.store(false, Ordering::SeqCst);
    })
}

/// Look for a newer version shortly after start and then once a day, and announce each one once.
#[cfg(windows)]
fn watch_for_updates(settings: Arc<RwLock<AppSettings>>) {
    use skyfsnap_application::ports::system::MemoryTrimmerPort;
    use skyfsnap_infra_win::memory::Win32MemoryTrimmer;
    use skyfsnap_infra_win::toast_window::show_update_toast;
    use skyfsnap_infra_win::update_check::check_for_update;
    use std::time::Duration;

    let _ = std::thread::Builder::new()
        .name("skyfsnap-updates".to_string())
        .spawn(move || {
            let mut announced = None;
            // Stay out of the way while Windows is starting.
            std::thread::sleep(Duration::from_secs(60));
            loop {
                if settings.read().is_ok_and(|s| s.check_updates) {
                    // Being offline is normal: try again tomorrow.
                    let newer = check_for_update().unwrap_or_default();
                    Win32MemoryTrimmer::new().trim_working_set();
                    if let Some(version) = newer.filter(|v| announced != Some(*v)) {
                        announced = Some(version);
                        show_update_toast(version);
                    }
                }
                std::thread::sleep(Duration::from_secs(24 * 60 * 60));
            }
        });
}

/// The tray menu command: open the download page of a known update, or look for one now.
#[cfg(windows)]
fn check_updates_now() {
    use skyfsnap_domain::release::Version;
    use skyfsnap_infra_win::toast_window::{show_status_toast, show_update_toast};
    use skyfsnap_infra_win::update_check::{check_for_update, known_update, open_web_page};

    if let Some(version) = known_update() {
        open_web_page(&version.page());
        return;
    }
    let _ = std::thread::Builder::new().spawn(|| match check_for_update() {
        Ok(Some(version)) => show_update_toast(version),
        Ok(None) => show_status_toast(
            tr("Bạn đang dùng bản mới nhất", "You have the latest version"),
            &format!("SkyfSnap {}", Version::current()),
            None,
        ),
        Err(e) => show_status_toast(
            tr("Không kiểm tra được bản mới", "Couldn't check for updates"),
            &e.to_string(),
            None,
        ),
    });
}

#[cfg(windows)]
fn handle_recorded_video(
    summary: &skyfsnap_domain::recording::RecordingSummary,
    copied_file_to_clipboard: bool,
    settings: &skyfsnap_domain::settings::AppSettings,
    clock: &dyn ClockPort,
    history_store: &dyn HistoryStorePort,
    post_hook: &dyn PostActionHookPort,
) {
    use skyfsnap_infra_win::toast_window::show_status_toast;

    let now = clock.now_local();
    let ts = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        now.year, now.month, now.day, now.hour, now.minute, now.second
    );
    let _ = history_store.record_capture(HistoryEntry {
        timestamp: ts,
        width: summary.region.width,
        height: summary.region.height,
        file_path: summary.output_path.clone(),
        kind: "video".to_string(),
    });
    if !settings.post_action_command.trim().is_empty() {
        let _ = post_hook.execute_hook(&settings.post_action_command, &summary.output_path);
    }

    let size_str = if summary.file_bytes >= 1024 * 1024 {
        format!("{:.2} MB", summary.file_bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.1} KB", summary.file_bytes as f64 / 1024.0)
    };
    let secs = summary.duration_ms / 1000;
    let title = if copied_file_to_clipboard {
        tr(
            "Video sẵn sàng & Đã Copy file ✓",
            "Video ready, file copied ✓",
        )
    } else {
        tr("Đã lưu Video ✓", "Video saved ✓")
    };
    let detail = tf!(
        "{} • {:02}:{:02} • {} — Ctrl+V để gửi ngay!",
        "{} • {:02}:{:02} • {} • Ctrl+V to send it",
        settings.recording.preset.display_name(),
        secs / 60,
        secs % 60,
        size_str
    );
    show_status_toast(title, &detail, Some(summary.output_path.clone()));
}

#[cfg(windows)]
fn report_capture_error(res: AppResult<CaptureOutcome>) {
    use skyfsnap_infra_win::toast_window::show_status_toast;
    match res {
        Ok(_) => {}
        Err(ApplicationError::NoLastRegion) => show_status_toast(
            tr("Chưa có vùng chụp trước đó", "No previous region yet"),
            tr(
                "Hãy chụp một vùng trước, rồi mới dùng Chụp lại vùng cũ.",
                "Capture a region first, then use Capture last region.",
            ),
            None,
        ),
        Err(e) => show_status_toast(
            tr("Lỗi chụp màn hình", "Couldn't capture the screen"),
            &e.to_string(),
            None,
        ),
    }
}

#[cfg(windows)]
fn handle_pin_result(res: AppResult<bool>) {
    use skyfsnap_infra_win::toast_window::show_status_toast;
    match res {
        Ok(true) => {}
        Ok(false) => {
            show_status_toast(
                tr("Clipboard chưa có ảnh", "No image in the clipboard"),
                tr(
                    "Chụp hoặc Copy một ảnh trước, rồi chọn Ghim ảnh để ghim nổi lên màn hình.",
                    "Capture or copy an image first, then choose Pin image to keep it on screen.",
                ),
                None,
            );
        }
        Err(e) => {
            show_status_toast(
                tr("Lỗi ghim ảnh", "Couldn't pin the image"),
                &e.to_string(),
                None,
            );
        }
    }
}

#[cfg(windows)]
fn handle_ocr_result(res: AppResult<OcrRegionOutcome>) {
    use skyfsnap_infra_win::toast_window::show_status_toast;
    match res {
        Ok(OcrRegionOutcome::Extracted {
            text,
            word_count,
            qr_codes,
        }) => {
            let preview: String = text.replace('\n', " ").chars().take(72).collect();
            let title = if !qr_codes.is_empty() && word_count == 0 {
                tr("Đã quét & Copy mã QR ✓", "QR code copied ✓")
            } else {
                tr("Đã trích xuất & Copy chữ (OCR) ✓", "Text copied (OCR) ✓")
            };
            show_status_toast(title, &preview, None);
        }
        Ok(OcrRegionOutcome::Empty) => {
            show_status_toast(
                tr("Không nhận diện được chữ/QR", "No text or QR code found"),
                tr(
                    "Hãy chọn vùng chứa chữ rõ nét hơn hoặc mã QR.",
                    "Select an area with clearer text or a QR code.",
                ),
                None,
            );
        }
        Ok(OcrRegionOutcome::Cancelled) => {}
        Err(e) => {
            show_status_toast(
                tr("Lỗi OCR", "Couldn't read text (OCR)"),
                &e.to_string(),
                None,
            );
        }
    }
}

#[cfg(target_os = "macos")]
pub fn run(command: LaunchCommand) -> AppResult<BootstrapOutcome> {
    use skyfsnap_infra_mac::alias_registry::MacOsAliasRegistry;
    use skyfsnap_infra_mac::capture_sck::MacOsScreenCapturer;
    use skyfsnap_infra_mac::clipboard::MacOsClipboardAdapter;
    use skyfsnap_infra_mac::editor_appkit::MacOsPreviewEditor;
    use skyfsnap_infra_mac::memory::MacOsMemoryTrimmer;
    use skyfsnap_infra_mac::ocr_vision::MacOsVisionOcrAdapter;
    use skyfsnap_infra_mac::overlay_appkit::MacOsOverlayHost;
    use skyfsnap_infra_mac::pin_window::MacOsPinWindow;
    use skyfsnap_infra_mac::recorder_vt::MacOsVideoRecorder;
    use skyfsnap_infra_mac::scroll_mac::MacOsScrollCapturer;
    use skyfsnap_infra_mac::settings_appkit::MacOsSettingsWindow;
    use skyfsnap_infra_mac::single_instance::MacOsSingleInstance;
    use skyfsnap_infra_mac::startup::MacOsStartupManager;
    use skyfsnap_infra_mac::toast_window::MacOsPreviewToast;
    use skyfsnap_infra_mac::tray_hotkey::MacOsTrayHost;
    use skyfsnap_infra_mac::window_detect::MacOsWindowDetector;

    let config_repo = Arc::new(IniConfigRepository::new(IniConfigRepository::default_path()));
    let single_instance = MacOsSingleInstance::new();
    let alias_registry = Arc::new(MacOsAliasRegistry::new());
    let startup_mgr = Arc::new(MacOsStartupManager::new());
    let tray_host = MacOsTrayHost::new();
    let memory_trimmer = MacOsMemoryTrimmer::new();
    let settings_window = MacOsSettingsWindow::new();

    let capturer = MacOsScreenCapturer::new();
    let window_detector = MacOsWindowDetector::new();
    let overlay = MacOsOverlayHost::new();
    let clipboard = Arc::new(MacOsClipboardAdapter::new());
    let encoder = Arc::new(PureRustImageEncoder::new());
    let _gif_encoder = Arc::new(PureRustGifEncoder::new());
    let recorder = MacOsVideoRecorder::new();
    let beautifier = Arc::new(PureRustImageBeautifier::new());
    let storage = Arc::new(FsStorageAdapter::new());
    let clock = Arc::new(SystemClockAdapter::new());
    let toast = MacOsPreviewToast::new();
    let editor = MacOsPreviewEditor::new();
    let pin_window = MacOsPinWindow::new();
    let ocr_engine = MacOsVisionOcrAdapter::new();
    let qr_decoder = PureRustQrDecoder::new();
    let scroll_capturer = MacOsScrollCapturer::new();
    let scroll_stitcher = PureRustScrollStitcher::new();

    let initial_settings = ManageSettingsUseCase::new(config_repo.as_ref(), startup_mgr.as_ref())
        .load()
        .unwrap_or_default();
    let live_settings = Arc::new(RwLock::new(initial_settings));

    let capture_uc = CaptureRegionUseCase::new(
        &capturer,
        &window_detector,
        &overlay,
        Arc::clone(&clipboard),
        encoder,
        beautifier,
        Arc::clone(&storage),
        Arc::clone(&clock),
        &toast,
        &editor,
        &memory_trimmer,
    );

    let record_uc = RecordVideoUseCase::new(
        &capturer,
        &window_detector,
        &overlay,
        &recorder,
        clipboard.as_ref(),
        storage.as_ref(),
        clock.as_ref(),
        &memory_trimmer,
    );

    let pin_uc = PinImageUseCase::new(clipboard.as_ref(), &pin_window, &memory_trimmer);
    let ocr_uc = RunOcrUseCase::new(
        &capturer,
        &window_detector,
        &overlay,
        &ocr_engine,
        &qr_decoder,
        clipboard.as_ref(),
        &memory_trimmer,
    );
    let scroll_uc = ScrollCaptureUseCase::new(
        &capturer,
        &window_detector,
        &overlay,
        &scroll_capturer,
        &scroll_stitcher,
        &memory_trimmer,
    );

    let bootstrap = BootstrapUseCase::new(
        config_repo.as_ref(),
        &single_instance,
        alias_registry.as_ref(),
        &tray_host,
        &memory_trimmer,
    );

    bootstrap.execute_with_dispatcher(command, &mut |action, _boot_settings| {
        if action == AppAction::OpenSettings {
            let current = live_settings.read().map(|g| g.clone()).unwrap_or_default();
            let repo_save = Arc::clone(&config_repo);
            let startup_save = Arc::clone(&startup_mgr);
            let live_save = Arc::clone(&live_settings);
            let on_save_settings = Arc::new(move |updated| {
                let uc = ManageSettingsUseCase::new(repo_save.as_ref(), startup_save.as_ref());
                let saved = uc.update(updated)?;
                if let Ok(mut guard) = live_save.write() {
                    *guard = saved.clone();
                }
                Ok(saved)
            });
            let alias_reg = Arc::clone(&alias_registry);
            let alias_unreg = Arc::clone(&alias_registry);
            settings_window.open_settings(
                current,
                SettingsCallbacks {
                    on_save_settings,
                    on_register_alias: Arc::new(move || alias_reg.register_alias()),
                    on_unregister_alias: Arc::new(move || alias_unreg.unregister_alias()),
                    on_trigger_action: Arc::new(|_| {}),
                },
            );
            return;
        }

        let current_settings = live_settings.read().map(|g| g.clone()).unwrap_or_default();
        match action {
            AppAction::CaptureRegion => {
                let _ = capture_uc.execute_interactive(&current_settings);
            }
            AppAction::CaptureFullscreen => {
                let _ = capture_uc.execute_fullscreen(&current_settings);
            }
            AppAction::CaptureActiveWindow => {
                let _ = capture_uc.execute_active_window(&current_settings);
            }
            AppAction::CaptureLastRegion => {
                let _ = capture_uc.execute_last_region(&current_settings);
            }
            AppAction::RecordRegion => {
                let _ = record_uc.execute_interactive(&current_settings);
            }
            AppAction::PinClipboard => {
                let _ = pin_uc.pin_from_clipboard();
            }
            AppAction::OcrRegion => {
                let _ = ocr_uc.execute_interactive();
            }
            AppAction::CaptureScrolling => {
                if let Ok(ScrollCaptureOutcome::Stitched { image, region, .. }) =
                    scroll_uc.execute_interactive(20)
                {
                    let _ = capture_uc.deliver_external_image(
                        image,
                        region,
                        &current_settings,
                        EditorHooks::default(),
                    );
                }
            }
            _ => {}
        }
    })
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn run(_command: LaunchCommand) -> AppResult<BootstrapOutcome> {
    Err(skyfsnap_application::error::ApplicationError::Unsupported(
        "skyfSnap targets Windows 10/11 and macOS 12.3+".to_string(),
    ))
}
