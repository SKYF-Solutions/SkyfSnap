//! Native Windows Settings window (`Win32SettingsWindow`): lifecycle, input and state changes.
//!
//! Geometry and painting live in `settings_view`. Every change is saved and applied immediately.

use skyfsnap_domain::i18n::{tr, use_language, LanguageChoice};
use skyfsnap_domain::tf;
use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::system::{
    MemoryTrimmerPort, SettingsCallbacks, SettingsWindowPort,
};
use skyfsnap_domain::action::AppAction;
use skyfsnap_domain::beautifier::BackgroundPreset;
use skyfsnap_domain::hotkey::{HotkeyBinding, KeyCode, Modifiers};
use skyfsnap_domain::recording::VideoPreset;
use skyfsnap_domain::settings::{AppSettings, AppTheme, ImageFormat};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{BOOL, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CAPTION_COLOR};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_CONTROL, VK_ESCAPE, VK_F1, VK_F12,
    VK_MENU, VK_RETURN, VK_SHIFT, VK_SNAPSHOT, VK_SPACE, VK_TAB,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    KillTimer, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassW, SetForegroundWindow,
    SetTimer, SetWindowPos, SetWindowTextW, ShowWindow, SystemParametersInfoW, TranslateMessage,
    UnregisterClassW, CS_HREDRAW, CS_VREDRAW, IDC_ARROW, MSG, SPI_GETCLIENTAREAANIMATION,
    SPI_GETWORKAREA, SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOW, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_PAINT, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WNDCLASSW, WS_CAPTION,
    WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
};

use crate::configure_window_theme_and_dpi;
use crate::encode_wide;
use crate::load_app_icon;
use crate::memory::Win32MemoryTrimmer;
use crate::settings_view::{
    chrome_rgb, create_gfx, editable_binding, is_fixed_print_screen, layout, paint, Anim,
    SettingsGfx,
};

/// Defined here to avoid enabling the whole `Win32_UI_Controls` feature.
const WM_MOUSELEAVE: u32 = 0x02A3;
const WIN_W: i32 = 900;
const WIN_H: i32 = 600;
const TIMER_FRAME: usize = 1;
const TIMER_STATUS: usize = 2;
const FRAME_MS: u32 = 15;

static ACTIVE_SETTINGS_HWND: AtomicIsize = AtomicIsize::new(0);

#[derive(Default)]
pub struct Win32SettingsWindow;

impl Win32SettingsWindow {
    pub fn new() -> Self {
        Self
    }
}

impl SettingsWindowPort for Win32SettingsWindow {
    fn open_settings(&self, current: AppSettings, callbacks: SettingsCallbacks) {
        let existing = ACTIVE_SETTINGS_HWND.load(Ordering::SeqCst);
        if existing != 0 {
            let hwnd = HWND(existing as *mut _);
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
            }
            return;
        }

        let _ = std::thread::Builder::new()
            .name("skyfsnap-settings".to_string())
            .spawn(move || {
                let _ = run_settings_window(current, callbacks);
                Win32MemoryTrimmer::new().trim_working_set();
            });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    Capture,
    Showcase,
    Video,
    Hotkeys,
    System,
}

impl Page {
    pub(crate) const ALL: [Self; 5] = [
        Self::Capture,
        Self::Showcase,
        Self::Video,
        Self::Hotkeys,
        Self::System,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ControlHit {
    Nav(Page),
    CaptureNow,
    Run(AppAction),
    OpenSaveFolder,
    ToggleOpenEditor,
    ToggleBeautifier,
    ToggleAutoCopy,
    ToggleInstantRelease,
    ToggleAutoSave,
    TogglePreviewToast,
    ToggleRecordAudio,
    ToggleShowCursor,
    ToggleCopyVideoFile,
    ToggleLaunchAtLogin,
    ToggleCheckUpdates,
    Theme(AppTheme),
    Language(LanguageChoice),
    BgPreset(usize),
    BgPad(u32),
    Format(ImageFormat),
    Video(VideoPreset),
    RegisterAlias,
    UnregisterAlias,
    EditHotkey(usize),
}

pub(crate) const EDITABLE_HOTKEYS: [AppAction; 5] = [
    AppAction::CaptureRegion,
    AppAction::RecordRegion,
    AppAction::CaptureScrolling,
    AppAction::OcrRegion,
    AppAction::PinClipboard,
];

pub(crate) fn hotkey_name(action: AppAction) -> &'static str {
    match action {
        AppAction::CaptureRegion => tr("Chụp vùng", "Capture region"),
        AppAction::RecordRegion => tr("Quay video", "Record video"),
        AppAction::CaptureScrolling => tr("Chụp cuộn trang", "Scrolling capture"),
        AppAction::OcrRegion => tr("Đọc chữ, quét QR", "Read text, scan QR"),
        _ => tr("Ghim ảnh", "Pin image"),
    }
}

pub(crate) struct SettingsState {
    pub(crate) settings: AppSettings,
    /// Last settings accepted by the save callback, restored when a save fails.
    saved: AppSettings,
    callbacks: SettingsCallbacks,
    pub(crate) page: Page,
    pub(crate) hover: Option<ControlHit>,
    /// Keyboard focus; only set (and drawn) once the user navigates with Tab.
    pub(crate) focus: Option<ControlHit>,
    pub(crate) status: String,
    pub(crate) status_is_error: bool,
    status_until: Option<Instant>,
    pub(crate) editing_hotkey: Option<usize>,
    pub(crate) anim: Anim,
    reduced_motion: bool,
    dpi_scale: f32,
    pub(crate) client_w: f32,
    pub(crate) client_h: f32,
    pub(crate) gfx: SettingsGfx,
}

impl SettingsState {
    fn say(&mut self, text: impl Into<String>, is_error: bool) {
        self.status = text.into();
        self.status_is_error = is_error;
        let secs = if is_error { 7 } else { 3 };
        self.status_until = Some(Instant::now() + Duration::from_secs(secs));
    }

    fn hit_test(&self, lparam: LPARAM) -> Option<ControlHit> {
        let x = (lparam.0 & 0xFFFF) as i16 as f32 / self.dpi_scale;
        let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / self.dpi_scale;
        layout(self.page, self.client_w, self.client_h)
            .into_iter()
            .find(|(r, _)| x >= r.left && x <= r.right && y >= r.top && y <= r.bottom)
            .map(|(_, h)| h)
    }

    fn move_focus(&mut self, back: bool) {
        let regions = layout(self.page, self.client_w, self.client_h);
        let n = regions.len();
        let current = regions.iter().position(|(_, h)| Some(*h) == self.focus);
        let next = match (current, back) {
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
            (None, false) => 0,
            (None, true) => n - 1,
        };
        self.focus = Some(regions[next].1);
    }

    /// Re-read the client size, e.g. after moving to a monitor with another scale factor.
    fn resize(&mut self, hwnd: HWND, dpi: f32) {
        let (w, h) = client_size(hwnd);
        self.dpi_scale = dpi / 96.0;
        self.client_w = w as f32 / self.dpi_scale;
        self.client_h = h as f32 / self.dpi_scale;
        unsafe {
            self.gfx.rt.SetDpi(dpi, dpi);
            let _ = self.gfx.rt.Resize(&D2D_SIZE_U {
                width: w,
                height: h,
            });
        }
    }
}

thread_local! {
    static SETTINGS_PTR: RefCell<Option<*mut SettingsState>> = const { RefCell::new(None) };
}

fn client_size(hwnd: HWND) -> (u32, u32) {
    let mut client = RECT::default();
    let _ = unsafe { GetClientRect(hwnd, &mut client) };
    (
        (client.right - client.left).max(1) as u32,
        (client.bottom - client.top).max(1) as u32,
    )
}

pub(crate) fn animations_disabled() -> bool {
    let mut enabled = BOOL(1);
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut enabled as *mut BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    !enabled.as_bool()
}

/// Title bar follows the theme; the caption tint needs Windows 11 and is ignored elsewhere.
pub(crate) fn apply_chrome(hwnd: HWND, theme: AppTheme) -> f32 {
    let dpi = configure_window_theme_and_dpi(hwnd, theme == AppTheme::Dark);
    let rgb = chrome_rgb(theme);
    let bgr = ((rgb & 0xFF) << 16) | (rgb & 0xFF00) | (rgb >> 16);
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            (&bgr as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    };
    dpi
}

/// Repaint now and keep animating until everything has settled.
fn refresh(hwnd: HWND) {
    unsafe {
        let _ = SetTimer(hwnd, TIMER_FRAME, FRAME_MS, None);
        let _ = InvalidateRect(hwnd, None, false);
    }
}

fn window_title() -> &'static str {
    tr("SkyfSnap — Cài đặt", "SkyfSnap — Settings")
}

fn run_settings_window(current: AppSettings, callbacks: SettingsCallbacks) -> AppResult<()> {
    let class_name = format!(
        "skyfSnap_SettingsD2D_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    );
    let class_wide = encode_wide(&class_name);
    let title_wide = encode_wide(window_title());

    let hmodule = unsafe { GetModuleHandleW(None) }
        .map_err(|e| ApplicationError::Overlay(format!("GetModuleHandleW: {e}")))?;
    let hinstance = HINSTANCE(hmodule.0);
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();

    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(settings_wnd_proc),
        hInstance: hinstance,
        hIcon: load_app_icon(hinstance, 0),
        hCursor: cursor,
        lpszClassName: PCWSTR(class_wide.as_ptr()),
        ..Default::default()
    };
    if unsafe { RegisterClassW(&wc) } == 0 {
        return Err(ApplicationError::Overlay(
            "RegisterClassW settings failed".to_string(),
        ));
    }
    let _class_guard = ClassGuard {
        class_wide: class_wide.clone(),
        hinstance,
    };

    let mut work = RECT::default();
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut work as *mut RECT).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    let x = work.left + ((work.right - work.left) - WIN_W) / 2;
    let y = work.top + ((work.bottom - work.top) - WIN_H) / 2;

    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            PCWSTR(class_wide.as_ptr()),
            PCWSTR(title_wide.as_ptr()),
            style,
            x,
            y,
            WIN_W,
            WIN_H,
            None,
            None,
            hinstance,
            None,
        )
    }
    .map_err(|e| ApplicationError::Overlay(format!("CreateWindowExW settings: {e}")))?;

    ACTIVE_SETTINGS_HWND.store(hwnd.0 as isize, Ordering::SeqCst);

    let dpi = apply_chrome(hwnd, current.theme);
    let dpi_scale = dpi / 96.0;
    if (dpi_scale - 1.0).abs() > 0.05 {
        let work_w = work.right - work.left;
        let work_h = work.bottom - work.top;
        let scaled_w = (((WIN_W as f32) * dpi_scale).round() as i32).min(work_w - 24);
        let scaled_h = (((WIN_H as f32) * dpi_scale).round() as i32).min(work_h - 24);
        let sx = work.left + (work_w - scaled_w) / 2;
        let sy = work.top + (work_h - scaled_h) / 2;
        let _ = unsafe { SetWindowPos(hwnd, None, sx, sy, scaled_w, scaled_h, SWP_NOZORDER) };
    }

    let (cw, ch) = client_size(hwnd);
    let mut state = SettingsState {
        saved: current.clone(),
        page: Page::Capture,
        anim: Anim::settled(&current, Page::Capture),
        settings: current,
        callbacks,
        hover: None,
        focus: None,
        status: String::new(),
        status_is_error: false,
        status_until: None,
        editing_hotkey: None,
        reduced_motion: animations_disabled(),
        dpi_scale,
        client_w: cw as f32 / dpi_scale,
        client_h: ch as f32 / dpi_scale,
        gfx: create_gfx(hwnd, cw, ch, dpi)?,
    };

    SETTINGS_PTR.with(|slot| *slot.borrow_mut() = Some(&mut state as *mut SettingsState));
    let _slot_guard = SlotGuard;

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = InvalidateRect(hwnd, None, false);
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    let _ = ACTIVE_SETTINGS_HWND.compare_exchange(
        hwnd.0 as isize,
        0,
        Ordering::SeqCst,
        Ordering::SeqCst,
    );
    Ok(())
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let handled = SETTINGS_PTR.with(|slot| {
        let Some(ptr) = *slot.borrow() else {
            return false;
        };
        let state = unsafe { &mut *ptr };

        match msg {
            WM_ERASEBKGND => true,
            WM_MOUSEMOVE => {
                let hover = state.hit_test(lparam);
                if hover != state.hover {
                    state.hover = hover;
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        let _ = TrackMouseEvent(&mut track);
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                }
                true
            }
            WM_MOUSELEAVE => {
                state.hover = None;
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
                true
            }
            WM_LBUTTONUP => {
                state.focus = None;
                state.editing_hotkey = None;
                if let Some(target) = state.hit_test(lparam) {
                    handle_control_click(hwnd, state, target);
                }
                refresh(hwnd);
                true
            }
            // Alt chords arrive as WM_SYSKEYDOWN; only claim them while recording a shortcut so
            // Alt+F4 and Alt+Space keep working.
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                let vk = wparam.0 as u16;
                if let Some(slot_idx) = state.editing_hotkey {
                    record_hotkey(state, slot_idx, vk);
                    refresh(hwnd);
                    return true;
                }
                if msg == WM_SYSKEYDOWN {
                    return false;
                }
                if vk == VK_ESCAPE.0 {
                    let _ = unsafe { DestroyWindow(hwnd) };
                } else if vk == VK_TAB.0 {
                    state.move_focus(is_down(VK_SHIFT.0));
                    refresh(hwnd);
                } else if vk == VK_RETURN.0 || vk == VK_SPACE.0 {
                    if let Some(target) = state.focus {
                        handle_control_click(hwnd, state, target);
                        refresh(hwnd);
                    }
                } else {
                    return false;
                }
                true
            }
            WM_KEYUP | WM_SYSKEYUP if state.editing_hotkey.is_some() => {
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
                true
            }
            WM_TIMER => {
                let now = Instant::now();
                let remaining = state
                    .status_until
                    .and_then(|until| until.checked_duration_since(now));
                if wparam.0 == TIMER_STATUS {
                    let _ = unsafe { KillTimer(hwnd, TIMER_STATUS) };
                    refresh(hwnd);
                    return true;
                }
                let moving = state.anim.step(
                    &state.settings,
                    state.page,
                    remaining.is_some(),
                    state.reduced_motion,
                );
                unsafe {
                    if !moving {
                        let _ = KillTimer(hwnd, TIMER_FRAME);
                        if let Some(left) = remaining {
                            // Sleep until the message expires instead of polling.
                            let ms = left.as_millis() as u32 + 20;
                            let _ = SetTimer(hwnd, TIMER_STATUS, ms, None);
                        }
                    }
                    let _ = InvalidateRect(hwnd, None, false);
                }
                true
            }
            WM_DPICHANGED => {
                let dpi = (wparam.0 & 0xFFFF) as f32;
                // SAFETY: For WM_DPICHANGED, `lparam` points to the suggested window rectangle.
                let r = unsafe { *(lparam.0 as *const RECT) };
                let _ = unsafe {
                    SetWindowPos(
                        hwnd,
                        None,
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    )
                };
                state.resize(hwnd, dpi);
                let _ = unsafe { InvalidateRect(hwnd, None, false) };
                true
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                unsafe {
                    let _ = BeginPaint(hwnd, &mut ps);
                }
                if paint(state).is_err() {
                    // The GPU device was lost (sleep, driver update): rebuild and repaint.
                    let (w, h) = client_size(hwnd);
                    if let Ok(gfx) = create_gfx(hwnd, w, h, state.dpi_scale * 96.0) {
                        state.gfx = gfx;
                        let _ = paint(state);
                    }
                }
                unsafe {
                    let _ = EndPaint(hwnd, &ps);
                }
                true
            }
            WM_CLOSE => {
                let _ = unsafe { DestroyWindow(hwnd) };
                true
            }
            WM_DESTROY => {
                unsafe { PostQuitMessage(0) };
                true
            }
            _ => false,
        }
    });

    if handled {
        LRESULT(0)
    } else {
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

fn is_down(vk: u16) -> bool {
    (unsafe { GetKeyState(i32::from(vk)) }) < 0
}

fn record_hotkey(state: &mut SettingsState, slot_idx: usize, vk: u16) {
    if vk == VK_ESCAPE.0 {
        state.editing_hotkey = None;
        return;
    }
    let Some(key) = vk_to_domain_key(vk) else {
        return;
    };
    let mut mods = Modifiers::NONE;
    for (vk, flag) in [
        (VK_CONTROL, Modifiers::CTRL),
        (VK_MENU, Modifiers::ALT),
        (VK_SHIFT, Modifiers::SHIFT),
    ] {
        if is_down(vk.0) {
            mods = mods.union(flag);
        }
    }
    if mods.is_empty() && key != KeyCode::PrintScreen {
        state.say(
            tr(
                "Phím tắt cần kèm Ctrl, Alt hoặc Shift",
                "A shortcut needs Ctrl, Alt or Shift",
            ),
            true,
        );
        return;
    }
    let action = EDITABLE_HOTKEYS[slot_idx];
    let label = hotkey_name(action);
    apply_hotkey_update(state, action, label, mods, key);
    state.editing_hotkey = None;
}

fn handle_control_click(hwnd: HWND, state: &mut SettingsState, hit: ControlHit) {
    let on_off = |on: bool, what: &str| match on {
        true => tf!("Đã bật {what}", "Turned on: {what}"),
        false => tf!("Đã tắt {what}", "Turned off: {what}"),
    };
    match hit {
        ControlHit::Nav(page) => {
            if page != state.page {
                state.page = page;
                state.hover = None;
                state.anim.enter_page();
            }
        }
        ControlHit::CaptureNow => run_action(hwnd, state, AppAction::CaptureRegion),
        ControlHit::Run(action) => run_action(hwnd, state, action),
        ControlHit::OpenSaveFolder => {
            let _ = std::fs::create_dir_all(&state.settings.save_dir);
            let dir_wide = encode_wide(&state.settings.save_dir.to_string_lossy());
            let open_wide = encode_wide("open");
            unsafe {
                ShellExecuteW(
                    hwnd,
                    PCWSTR(open_wide.as_ptr()),
                    PCWSTR(dir_wide.as_ptr()),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    SW_SHOW,
                );
            }
        }
        ControlHit::ToggleOpenEditor => {
            let v = &mut state.settings.open_editor_after_capture;
            *v = !*v;
            let msg = on_off(
                *v,
                tr(
                    "mở trình chỉnh sửa sau khi chụp",
                    "open the editor after capture",
                ),
            );
            persist_settings(state, msg);
        }
        ControlHit::ToggleBeautifier => {
            let v = &mut state.settings.beautifier.enabled;
            *v = !*v;
            let msg = on_off(*v, tr("khung nền", "backdrop"));
            persist_settings(state, msg);
        }
        ControlHit::ToggleAutoCopy => {
            let v = &mut state.settings.auto_copy_clipboard;
            *v = !*v;
            let msg = on_off(*v, tr("tự sao chép ảnh", "copy images automatically"));
            persist_settings(state, msg);
        }
        ControlHit::ToggleInstantRelease => {
            let v = &mut state.settings.instant_copy_on_release;
            *v = !*v;
            let msg = on_off(
                *v,
                tr("chụp ngay khi thả chuột", "capture on mouse release"),
            );
            persist_settings(state, msg);
        }
        ControlHit::ToggleAutoSave => {
            let v = &mut state.settings.auto_save;
            *v = !*v;
            let msg = on_off(*v, tr("tự lưu thành file", "save to a file automatically"));
            persist_settings(state, msg);
        }
        ControlHit::TogglePreviewToast => {
            let v = &mut state.settings.show_preview_toast;
            *v = !*v;
            let msg = on_off(*v, tr("ảnh thu nhỏ ở góc màn hình", "corner thumbnail"));
            persist_settings(state, msg);
        }
        ControlHit::ToggleRecordAudio => {
            let v = &mut state.settings.recording.record_audio;
            *v = !*v;
            let msg = on_off(*v, tr("ghi âm thanh máy tính", "record computer audio"));
            persist_settings(state, msg);
        }
        ControlHit::ToggleShowCursor => {
            let v = &mut state.settings.recording.show_cursor;
            *v = !*v;
            let msg = on_off(
                *v,
                tr("hiện con trỏ trong video", "show the pointer in videos"),
            );
            persist_settings(state, msg);
        }
        ControlHit::ToggleCopyVideoFile => {
            let v = &mut state.settings.recording.auto_copy_file_to_clipboard;
            *v = !*v;
            let msg = on_off(
                *v,
                tr(
                    "tự sao chép file video",
                    "copy the video file automatically",
                ),
            );
            persist_settings(state, msg);
        }
        ControlHit::ToggleLaunchAtLogin => {
            let v = &mut state.settings.launch_at_login;
            *v = !*v;
            let msg = on_off(*v, tr("khởi động cùng Windows", "start with Windows"));
            persist_settings(state, msg);
        }
        ControlHit::ToggleCheckUpdates => {
            let v = &mut state.settings.check_updates;
            *v = !*v;
            let msg = on_off(*v, tr("báo khi có bản mới", "new version notices"));
            persist_settings(state, msg);
        }
        ControlHit::Theme(theme) => {
            state.settings.theme = theme;
            let name = if theme == AppTheme::Dark {
                tr("tối", "dark")
            } else {
                tr("sáng", "light")
            };
            persist_settings(
                state,
                tf!(
                    "Đã chuyển sang giao diện {name}",
                    "Switched to the {name} theme"
                ),
            );
            apply_chrome(hwnd, state.settings.theme);
        }
        ControlHit::Language(language) => {
            state.settings.language = language;
            use_language(language);
            persist_settings(
                state,
                tr("Đã chuyển sang tiếng Việt", "Switched to English").into(),
            );
            // Falls back to the old language when saving failed.
            use_language(state.settings.language);
            let title = encode_wide(window_title());
            let _ = unsafe { SetWindowTextW(hwnd, PCWSTR(title.as_ptr())) };
        }
        ControlHit::BgPreset(idx) => {
            if let Some(&preset) = BackgroundPreset::ALL.get(idx) {
                state.settings.beautifier.enabled = true;
                state.settings.beautifier.preset = preset;
                persist_settings(
                    state,
                    tf!("Khung nền: {}", "Backdrop: {}", preset.display_name()),
                );
            }
        }
        ControlHit::BgPad(pad) => {
            state.settings.beautifier.enabled = true;
            state.settings.beautifier.padding = pad;
            persist_settings(
                state,
                tr("Đã đổi độ rộng viền", "Padding changed").to_string(),
            );
        }
        ControlHit::Format(format) => {
            state.settings.default_format = format;
            let name = format.extension().to_uppercase();
            persist_settings(
                state,
                tf!(
                    "Ảnh mới sẽ được lưu dạng {name}",
                    "New images will be saved as {name}"
                ),
            );
        }
        ControlHit::Video(preset) => {
            state.settings.recording.preset = preset;
            persist_settings(
                state,
                tf!(
                    "Kiểu quay: {}",
                    "Recording style: {}",
                    preset.display_name()
                ),
            );
        }
        ControlHit::RegisterAlias => match (state.callbacks.on_register_alias)() {
            Ok(_) => state.say(
                tr(
                    "Đã đăng ký lệnh ss. Thử Win+R rồi gõ ss",
                    "Registered the ss command. Try Win+R, then type ss",
                ),
                false,
            ),
            Err(e) => state.say(
                tf!(
                    "Chưa đăng ký được lệnh ss: {e}",
                    "Couldn't register the ss command: {e}"
                ),
                true,
            ),
        },
        ControlHit::UnregisterAlias => match (state.callbacks.on_unregister_alias)() {
            Ok(_) => state.say(
                tr(
                    "Đã gỡ lệnh ss và lối tắt trong Start Menu",
                    "Removed the ss command and its Start Menu shortcut",
                ),
                false,
            ),
            Err(e) => state.say(
                tf!(
                    "Chưa gỡ được lệnh ss: {e}",
                    "Couldn't remove the ss command: {e}"
                ),
                true,
            ),
        },
        ControlHit::EditHotkey(idx) => state.editing_hotkey = Some(idx),
    }
}

/// Close the window first so it does not end up in the capture.
fn run_action(hwnd: HWND, state: &SettingsState, action: AppAction) {
    let _ = unsafe { PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)) };
    (state.callbacks.on_trigger_action)(action);
}

fn vk_to_domain_key(vk: u16) -> Option<KeyCode> {
    if vk == VK_SNAPSHOT.0 {
        return Some(KeyCode::PrintScreen);
    }
    if (b'A' as u16..=b'Z' as u16).contains(&vk) {
        return Some(KeyCode::Letter((vk as u8) as char));
    }
    if (b'0' as u16..=b'9' as u16).contains(&vk) {
        return Some(KeyCode::Digit((vk as u8) as char));
    }
    if (VK_F1.0..=VK_F12.0).contains(&vk) {
        return match vk - VK_F1.0 {
            0 => Some(KeyCode::F1),
            1 => Some(KeyCode::F2),
            2 => Some(KeyCode::F3),
            3 => Some(KeyCode::F4),
            4 => Some(KeyCode::F5),
            5 => Some(KeyCode::F6),
            6 => Some(KeyCode::F7),
            7 => Some(KeyCode::F8),
            8 => Some(KeyCode::F9),
            9 => Some(KeyCode::F10),
            10 => Some(KeyCode::F11),
            11 => Some(KeyCode::F12),
            _ => None,
        };
    }
    None
}

fn apply_hotkey_update(
    state: &mut SettingsState,
    action: AppAction,
    label: &str,
    modifiers: Modifiers,
    key: KeyCode,
) {
    let hotkeys = &mut state.settings.hotkeys;
    if let Some(existing) = hotkeys
        .iter_mut()
        .find(|hk| hk.action == action && !is_fixed_print_screen(hk))
    {
        existing.modifiers = modifiers;
        existing.key = key;
    } else {
        let next_id = hotkeys.iter().map(|h| h.id).max().unwrap_or(0) + 1;
        hotkeys.push(HotkeyBinding::new(next_id, action, modifiers, key));
    }
    let chord = editable_binding(&state.settings, action)
        .unwrap_or(HotkeyBinding::new(0, action, modifiers, key))
        .format();
    persist_settings(state, format!("{label}: {chord}"));
}

/// Save the edited settings; on failure the UI goes back to what is really in effect.
fn persist_settings(state: &mut SettingsState, message: String) {
    match (state.callbacks.on_save_settings)(state.settings.clone()) {
        Ok(saved) => {
            state.saved = saved.clone();
            state.settings = saved;
            state.say(message, false);
        }
        Err(e) => {
            state.settings = state.saved.clone();
            state.say(tf!("Chưa lưu được: {e}", "Couldn't save: {e}"), true);
        }
    }
}

struct SlotGuard;
impl Drop for SlotGuard {
    fn drop(&mut self) {
        SETTINGS_PTR.with(|slot| *slot.borrow_mut() = None);
    }
}

struct ClassGuard {
    class_wide: Vec<u16>,
    hinstance: HINSTANCE,
}
impl Drop for ClassGuard {
    fn drop(&mut self) {
        let _ = unsafe { UnregisterClassW(PCWSTR(self.class_wide.as_ptr()), self.hinstance) };
    }
}
