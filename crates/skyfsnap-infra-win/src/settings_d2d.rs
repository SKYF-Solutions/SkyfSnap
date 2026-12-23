//! Native Windows Direct2D Feature Control Hub & Settings Window (`Win32SettingsWindow`).
//!
//! Light Mode by default (with live Light/Dark switch), HiDPI-scaled cleanly on 4K monitors.
//! Manages quick actions, feature toggles, Pastel/Transparent Showcase backgrounds, padding,
//! output format (PNG/WebP/JPEG), login auto-start, and the `ss` quick-launch alias.

use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::system::{
    MemoryTrimmerPort, SettingsCallbacks, SettingsWindowPort,
};
use skyfsnap_domain::action::AppAction;
use skyfsnap_domain::beautifier::BackgroundPreset;
use skyfsnap_domain::hotkey::{HotkeyBinding, KeyCode, Modifiers};
use skyfsnap_domain::recording::VideoPreset;
use skyfsnap_domain::settings::{AppSettings, AppTheme, ImageFormat};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1RenderTarget,
    ID2D1SolidColorBrush, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_TEXT_ALIGNMENT_CENTER,
};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CONTROL, VK_ESCAPE, VK_F1, VK_F12, VK_MENU, VK_SHIFT, VK_SNAPSHOT,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassW, SetForegroundWindow, SetWindowPos,
    ShowWindow, SystemParametersInfoW, TranslateMessage, UnregisterClassW, CS_HREDRAW, CS_VREDRAW,
    IDC_ARROW, MSG, SPI_GETWORKAREA, SWP_NOZORDER, SW_SHOW, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONUP, WM_PAINT, WNDCLASSW, WS_CAPTION,
    WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
};

use crate::configure_window_theme_and_dpi;
use crate::encode_wide;
use crate::load_app_icon;
use crate::memory::Win32MemoryTrimmer;

const WIN_W: i32 = 844;
const WIN_H: i32 = 736;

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

#[derive(Clone, Copy, PartialEq, Eq)]
enum ControlHit {
    QuickCapture,
    QuickRecordVideo,
    QuickScroll,
    QuickOcr,
    QuickPin,
    OpenSaveFolder,
    ToggleOpenEditor,
    ToggleBeautifier,
    ToggleAutoCopy,
    ToggleInstantRelease,
    ToggleAutoSave,
    TogglePreviewToast,
    ToggleRecordAudio,
    ToggleLaunchAtLogin,
    ToggleTheme,
    BgPreset(usize),
    BgPad(u32),
    FormatPng,
    FormatWebp,
    FormatJpeg,
    VideoChatMp4,
    VideoSmooth60,
    VideoGifCompact,
    RegisterAlias,
    UnregisterAlias,
    EditHotkey(usize),
}

const EDITABLE_HOTKEYS: [(AppAction, &str); 5] = [
    (AppAction::CaptureRegion, "Chụp vùng"),
    (AppAction::RecordRegion, "Quay Video"),
    (AppAction::CaptureScrolling, "Cuộn trang"),
    (AppAction::OcrRegion, "OCR / QR"),
    (AppAction::PinClipboard, "Ghim ảnh"),
];

struct SettingsGfx {
    rt: ID2D1HwndRenderTarget,
    font_title: IDWriteTextFormat,
    font_section: IDWriteTextFormat,
    font_body: IDWriteTextFormat,
    font_sub: IDWriteTextFormat,
    font_btn: IDWriteTextFormat,
}

struct SettingsState {
    settings: AppSettings,
    callbacks: SettingsCallbacks,
    status: String,
    editing_hotkey: Option<usize>,
    dpi_scale: f32,
    client_w: f32,
    client_h: f32,
    gfx: SettingsGfx,
}

thread_local! {
    static SETTINGS_PTR: RefCell<Option<*mut SettingsState>> = const { RefCell::new(None) };
}

fn run_settings_window(current: AppSettings, callbacks: SettingsCallbacks) -> AppResult<()> {
    let class_name = format!(
        "skyfSnap_SettingsD2D_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    );
    let class_wide = encode_wide(&class_name);
    let title_wide = encode_wide("SkyfSnap (ss) — Quản lý tính năng & Cài đặt");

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

    let dpi = configure_window_theme_and_dpi(hwnd, current.theme == AppTheme::Dark);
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

    let mut client = RECT::default();
    let _ = unsafe { GetClientRect(hwnd, &mut client) };
    let cw = (client.right - client.left).max(1) as u32;
    let ch = (client.bottom - client.top).max(1) as u32;

    let gfx = create_settings_gfx(hwnd, cw, ch, dpi)?;
    let mut state = SettingsState {
        settings: current,
        callbacks,
        status: "Mọi thay đổi được lưu tự động và áp dụng ngay lập tức (Live Reload).".to_string(),
        editing_hotkey: None,
        dpi_scale,
        client_w: cw as f32 / dpi_scale,
        client_h: ch as f32 / dpi_scale,
        gfx,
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

fn create_settings_gfx(hwnd: HWND, w: u32, h: u32, dpi: f32) -> AppResult<SettingsGfx> {
    let err = |msg: String| ApplicationError::Overlay(msg);
    let factory: ID2D1Factory =
        unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
            .map_err(|e| err(format!("D2D1CreateFactory: {e}")))?;

    let rt = unsafe {
        factory.CreateHwndRenderTarget(
            &D2D1_RENDER_TARGET_PROPERTIES {
                dpiX: dpi,
                dpiY: dpi,
                ..Default::default()
            },
            &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: D2D_SIZE_U {
                    width: w,
                    height: h,
                },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            },
        )
    }
    .map_err(|e| err(format!("CreateHwndRenderTarget: {e}")))?;

    let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
        .map_err(|e| err(format!("DWriteCreateFactory: {e}")))?;

    Ok(SettingsGfx {
        rt,
        font_title: make_font(&dwrite, 18.0, DWRITE_FONT_WEIGHT_BOLD, false)?,
        font_section: make_font(&dwrite, 12.5, DWRITE_FONT_WEIGHT_BOLD, false)?,
        font_body: make_font(&dwrite, 13.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, false)?,
        font_sub: make_font(&dwrite, 11.5, DWRITE_FONT_WEIGHT_NORMAL, false)?,
        font_btn: make_font(&dwrite, 12.5, DWRITE_FONT_WEIGHT_SEMI_BOLD, true)?,
    })
}

fn make_font(
    dwrite: &IDWriteFactory,
    size: f32,
    weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
    centered: bool,
) -> AppResult<IDWriteTextFormat> {
    let fmt = unsafe {
        dwrite.CreateTextFormat(
            w!("Segoe UI"),
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("vi-vn"),
        )
    }
    .map_err(|e| ApplicationError::Overlay(format!("CreateTextFormat: {e}")))?;
    if centered {
        let _ = unsafe { fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER) };
    }
    Ok(fmt)
}

fn build_hit_regions(cw: f32) -> Vec<(D2D_RECT_F, ControlHit)> {
    let mut regions = Vec::with_capacity(48);

    let btn_w = (cw - 48.0 - 40.0) / 6.0;
    let quick = [
        ControlHit::QuickCapture,
        ControlHit::QuickRecordVideo,
        ControlHit::QuickScroll,
        ControlHit::QuickOcr,
        ControlHit::QuickPin,
        ControlHit::OpenSaveFolder,
    ];
    for (i, hit) in quick.into_iter().enumerate() {
        let left = 24.0 + i as f32 * (btn_w + 8.0);
        regions.push((
            D2D_RECT_F {
                left,
                top: 56.0,
                right: left + btn_w,
                bottom: 90.0,
            },
            hit,
        ));
    }

    let toggles = [
        ControlHit::ToggleOpenEditor,
        ControlHit::ToggleBeautifier,
        ControlHit::ToggleAutoCopy,
        ControlHit::ToggleInstantRelease,
        ControlHit::ToggleAutoSave,
        ControlHit::ToggleRecordAudio,
        ControlHit::TogglePreviewToast,
        ControlHit::ToggleLaunchAtLogin,
    ];
    for (i, hit) in toggles.into_iter().enumerate() {
        let top = 132.0 + i as f32 * 52.0;
        regions.push((
            D2D_RECT_F {
                left: 24.0,
                top,
                right: 438.0,
                bottom: top + 44.0,
            },
            hit,
        ));
    }

    let rx = 458.0;
    let r_right = cw - 24.0;

    let swatch_w = (r_right - rx - 30.0) / 6.0;
    for i in 0..BackgroundPreset::ALL.len() {
        let left = rx + i as f32 * (swatch_w + 6.0);
        regions.push((
            D2D_RECT_F {
                left,
                top: 138.0,
                right: left + swatch_w,
                bottom: 172.0,
            },
            ControlHit::BgPreset(i),
        ));
    }

    let pad_w = (r_right - rx - 12.0) / 3.0;
    for (i, pad) in [28u32, 48u32, 72u32].into_iter().enumerate() {
        let left = rx + i as f32 * (pad_w + 6.0);
        regions.push((
            D2D_RECT_F {
                left,
                top: 182.0,
                right: left + pad_w,
                bottom: 210.0,
            },
            ControlHit::BgPad(pad),
        ));
    }

    let rw = (r_right - rx - 12.0) / 3.0;
    for (i, hit) in [
        ControlHit::FormatPng,
        ControlHit::FormatWebp,
        ControlHit::FormatJpeg,
    ]
    .into_iter()
    .enumerate()
    {
        let left = rx + i as f32 * (rw + 6.0);
        regions.push((
            D2D_RECT_F {
                left,
                top: 256.0,
                right: left + rw,
                bottom: 286.0,
            },
            hit,
        ));
    }

    for (i, hit) in [
        ControlHit::VideoChatMp4,
        ControlHit::VideoSmooth60,
        ControlHit::VideoGifCompact,
    ]
    .into_iter()
    .enumerate()
    {
        let left = rx + i as f32 * (rw + 6.0);
        regions.push((
            D2D_RECT_F {
                left,
                top: 326.0,
                right: left + rw,
                bottom: 356.0,
            },
            hit,
        ));
    }

    let alias_w = (r_right - rx - 8.0) / 2.0;
    regions.push((
        D2D_RECT_F {
            left: rx,
            top: 396.0,
            right: rx + alias_w,
            bottom: 428.0,
        },
        ControlHit::RegisterAlias,
    ));
    regions.push((
        D2D_RECT_F {
            left: rx + alias_w + 8.0,
            top: 396.0,
            right: r_right,
            bottom: 428.0,
        },
        ControlHit::UnregisterAlias,
    ));

    regions.push((
        D2D_RECT_F {
            left: rx,
            top: 438.0,
            right: r_right,
            bottom: 468.0,
        },
        ControlHit::ToggleTheme,
    ));

    for i in 0..EDITABLE_HOTKEYS.len() {
        let top = 484.0 + i as f32 * 22.0;
        regions.push((
            D2D_RECT_F {
                left: rx + 6.0,
                top,
                right: r_right - 6.0,
                bottom: top + 20.0,
            },
            ControlHit::EditHotkey(i),
        ));
    }

    regions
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
            WM_LBUTTONUP => {
                let x = (lparam.0 & 0xFFFF) as i16 as f32 / state.dpi_scale;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / state.dpi_scale;
                let hit = build_hit_regions(state.client_w)
                    .into_iter()
                    .find(|(r, _)| x >= r.left && x <= r.right && y >= r.top && y <= r.bottom)
                    .map(|(_, h)| h);
                if let Some(target) = hit {
                    handle_control_click(hwnd, state, target);
                    let _ = unsafe { InvalidateRect(hwnd, None, false) };
                }
                true
            }
            WM_KEYDOWN => {
                let vk = wparam.0 as u16;
                if let Some(slot_idx) = state.editing_hotkey {
                    if vk == VK_ESCAPE.0 {
                        state.editing_hotkey = None;
                        state.status = "Đã hủy đổi phím tắt.".to_string();
                        let _ = unsafe { InvalidateRect(hwnd, None, false) };
                        return true;
                    }
                    if let Some(key) = vk_to_domain_key(vk) {
                        let ctrl =
                            (unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } as u16 & 0x8000) != 0;
                        let alt =
                            (unsafe { GetKeyState(i32::from(VK_MENU.0)) } as u16 & 0x8000) != 0;
                        let shift =
                            (unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } as u16 & 0x8000) != 0;
                        let mut mods = Modifiers::NONE;
                        if ctrl {
                            mods = mods.union(Modifiers::CTRL);
                        }
                        if alt {
                            mods = mods.union(Modifiers::ALT);
                        }
                        if shift {
                            mods = mods.union(Modifiers::SHIFT);
                        }
                        if mods.is_empty() && key != KeyCode::PrintScreen {
                            state.status =
                                "Phím tắt cần kèm Ctrl, Alt hoặc Shift (hoặc PrintScreen)."
                                    .to_string();
                            let _ = unsafe { InvalidateRect(hwnd, None, false) };
                            return true;
                        }
                        let (action, label) = EDITABLE_HOTKEYS[slot_idx];
                        apply_hotkey_update(state, action, label, mods, key);
                        state.editing_hotkey = None;
                        let _ = unsafe { InvalidateRect(hwnd, None, false) };
                        return true;
                    }
                    return true;
                }
                if vk == VK_ESCAPE.0 {
                    let _ = unsafe { DestroyWindow(hwnd) };
                    return true;
                }
                false
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                unsafe {
                    let _ = BeginPaint(hwnd, &mut ps);
                    paint_settings(state);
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

fn handle_control_click(hwnd: HWND, state: &mut SettingsState, hit: ControlHit) {
    match hit {
        ControlHit::QuickCapture => {
            let _ = unsafe { PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)) };
            (state.callbacks.on_trigger_action)(AppAction::CaptureRegion);
        }
        ControlHit::QuickRecordVideo => {
            let _ = unsafe { PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)) };
            (state.callbacks.on_trigger_action)(AppAction::RecordRegion);
        }
        ControlHit::QuickScroll => {
            let _ = unsafe { PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)) };
            (state.callbacks.on_trigger_action)(AppAction::CaptureScrolling);
        }
        ControlHit::QuickOcr => {
            let _ = unsafe { PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)) };
            (state.callbacks.on_trigger_action)(AppAction::OcrRegion);
        }
        ControlHit::QuickPin => {
            let _ = unsafe { PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)) };
            (state.callbacks.on_trigger_action)(AppAction::PinClipboard);
        }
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
            state.status = format!("Đã mở thư mục: {}", state.settings.save_dir.display());
        }
        ControlHit::ToggleOpenEditor => {
            state.settings.open_editor_after_capture = !state.settings.open_editor_after_capture;
            persist_settings(state, "Mở Preview & Edit sau khi chụp");
        }
        ControlHit::ToggleBeautifier => {
            state.settings.beautifier.enabled = !state.settings.beautifier.enabled;
            persist_settings(state, "Nền Showcase (Bo góc + Đổ bóng)");
        }
        ControlHit::ToggleAutoCopy => {
            state.settings.auto_copy_clipboard = !state.settings.auto_copy_clipboard;
            persist_settings(state, "Tự động Copy vào Clipboard");
        }
        ControlHit::ToggleInstantRelease => {
            state.settings.instant_copy_on_release = !state.settings.instant_copy_on_release;
            persist_settings(state, "Thả chuột là chốt vùng ngay");
        }
        ControlHit::ToggleAutoSave => {
            state.settings.auto_save = !state.settings.auto_save;
            persist_settings(state, "Tự động lưu file sau khi chụp");
        }
        ControlHit::TogglePreviewToast => {
            state.settings.show_preview_toast = !state.settings.show_preview_toast;
            persist_settings(state, "Hiện Toast preview nổi");
        }
        ControlHit::ToggleRecordAudio => {
            state.settings.recording.record_audio = !state.settings.recording.record_audio;
            persist_settings(state, "Ghi âm hệ thống khi quay Video");
        }
        ControlHit::ToggleLaunchAtLogin => {
            state.settings.launch_at_login = !state.settings.launch_at_login;
            persist_settings(state, "Khởi động cùng Windows");
        }
        ControlHit::ToggleTheme => {
            state.settings.theme = match state.settings.theme {
                AppTheme::Light => AppTheme::Dark,
                AppTheme::Dark => AppTheme::Light,
            };
            let _ = configure_window_theme_and_dpi(hwnd, state.settings.theme == AppTheme::Dark);
            let label = if state.settings.theme == AppTheme::Light {
                "Giao diện: Sáng (Light Mode)"
            } else {
                "Giao diện: Tối (Dark Mode)"
            };
            persist_settings(state, label);
        }
        ControlHit::BgPreset(idx) => {
            if let Some(&preset) = BackgroundPreset::ALL.get(idx) {
                state.settings.beautifier.enabled = true;
                state.settings.beautifier.preset = preset;
                persist_settings(
                    state,
                    &format!("Màu nền Showcase: {}", preset.display_name()),
                );
            }
        }
        ControlHit::BgPad(pad) => {
            state.settings.beautifier.enabled = true;
            state.settings.beautifier.padding = pad;
            let name = match pad {
                28 => "Lề gọn",
                72 => "Lề rộng",
                _ => "Lề vừa (Chuẩn)",
            };
            persist_settings(state, &format!("Độ rộng nền Showcase: {name}"));
        }
        ControlHit::FormatPng => {
            state.settings.default_format = ImageFormat::Png;
            persist_settings(state, "Định dạng mặc định: PNG");
        }
        ControlHit::FormatWebp => {
            state.settings.default_format = ImageFormat::Webp;
            persist_settings(state, "Định dạng mặc định: WebP");
        }
        ControlHit::FormatJpeg => {
            state.settings.default_format = ImageFormat::Jpeg;
            persist_settings(state, "Định dạng mặc định: JPEG");
        }
        ControlHit::VideoChatMp4 => {
            state.settings.recording.preset = VideoPreset::ChatMp4;
            persist_settings(state, "Quay Video: Chat MP4 (siêu nhẹ, nét chữ UI)");
        }
        ControlHit::VideoSmooth60 => {
            state.settings.recording.preset = VideoPreset::Smooth60Mp4;
            persist_settings(state, "Quay Video: 60fps MP4 (mượt chuyển động)");
        }
        ControlHit::VideoGifCompact => {
            state.settings.recording.preset = VideoPreset::GifCompact;
            persist_settings(state, "Quay Video: GIF gọn (tự lặp cho chat)");
        }
        ControlHit::RegisterAlias => match (state.callbacks.on_register_alias)() {
            Ok(_) => {
                state.status =
                    "Đã đăng ký alias 'ss' ✓ (Win+R → ss hoặc Windows Search → ss)".to_string();
            }
            Err(e) => state.status = format!("Lỗi đăng ký alias: {e}"),
        },
        ControlHit::UnregisterAlias => match (state.callbacks.on_unregister_alias)() {
            Ok(_) => state.status = "Đã gỡ alias 'ss' và shortcut Start Menu.".to_string(),
            Err(e) => state.status = format!("Lỗi gỡ alias: {e}"),
        },
        ControlHit::EditHotkey(idx) => {
            state.editing_hotkey = Some(idx);
            let (_, label) = EDITABLE_HOTKEYS[idx];
            state.status = format!(
                "Đang gán phím tắt mới cho '{label}' — bấm tổ hợp phím (Ctrl/Alt/Shift + phím), Esc để hủy."
            );
        }
    }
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
    let mut candidate = state.settings.clone();
    if let Some(existing) = candidate.hotkeys.iter_mut().find(|hk| {
        hk.action == action
            && !(action == AppAction::CaptureRegion && hk.key == KeyCode::PrintScreen)
    }) {
        existing.modifiers = modifiers;
        existing.key = key;
    } else {
        let next_id = candidate.hotkeys.iter().map(|h| h.id).max().unwrap_or(0) + 1;
        candidate
            .hotkeys
            .push(HotkeyBinding::new(next_id, action, modifiers, key));
    }

    match (state.callbacks.on_save_settings)(candidate) {
        Ok(saved) => {
            state.settings = saved;
            let formatted = HotkeyBinding::new(0, action, modifiers, key).format();
            state.status = format!("Đã đổi phím tắt '{label}' → {formatted} ✓");
        }
        Err(e) => {
            state.status = format!("Phím tắt bị trùng hoặc không hợp lệ: {e}");
        }
    }
}

fn persist_settings(state: &mut SettingsState, label: &str) {
    match (state.callbacks.on_save_settings)(state.settings.clone()) {
        Ok(saved) => {
            state.settings = saved;
            state.status = format!("Đã lưu ✓  •  {label}");
        }
        Err(e) => {
            state.status = format!("Lỗi lưu cài đặt: {e}");
        }
    }
}

unsafe fn paint_settings(state: &SettingsState) {
    let rt = &state.gfx.rt;
    let cw = state.client_w;
    let ch = state.client_h;
    let is_light = state.settings.theme == AppTheme::Light;

    let bg = if is_light {
        brush(rt, 0.955, 0.965, 0.980, 1.0)
    } else {
        brush(rt, 0.075, 0.085, 0.115, 1.0)
    };
    let card = if is_light {
        brush(rt, 1.0, 1.0, 1.0, 1.0)
    } else {
        brush(rt, 0.115, 0.130, 0.175, 1.0)
    };
    let border = if is_light {
        brush(rt, 0.85, 0.88, 0.93, 1.0)
    } else {
        brush(rt, 0.20, 0.24, 0.32, 1.0)
    };
    let accent = brush(rt, 0.01, 0.52, 0.80, 1.0);
    let green = brush(rt, 0.06, 0.72, 0.48, 1.0);
    let btn_idle = if is_light {
        brush(rt, 0.90, 0.925, 0.96, 1.0)
    } else {
        brush(rt, 0.16, 0.19, 0.26, 1.0)
    };
    let fg_primary = if is_light {
        brush(rt, 0.08, 0.12, 0.19, 1.0)
    } else {
        brush(rt, 0.95, 0.97, 1.0, 1.0)
    };
    let muted = if is_light {
        brush(rt, 0.38, 0.45, 0.55, 1.0)
    } else {
        brush(rt, 0.65, 0.72, 0.82, 1.0)
    };
    let on_accent = brush(rt, 1.0, 1.0, 1.0, 1.0);
    let ring = if is_light {
        brush(rt, 0.08, 0.12, 0.19, 1.0)
    } else {
        brush(rt, 1.0, 1.0, 1.0, 1.0)
    };

    unsafe {
        rt.BeginDraw();
        rt.FillRectangle(
            &D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: cw,
                bottom: ch,
            },
            &bg,
        );

        draw_text(
            rt,
            &state.gfx.font_title,
            &fg_primary,
            "SkyfSnap (ss) — Trung tâm quản lý tính năng",
            D2D_RECT_F {
                left: 24.0,
                top: 14.0,
                right: cw - 220.0,
                bottom: 44.0,
            },
        );
        draw_text(
            rt,
            &state.gfx.font_sub,
            &muted,
            "v0.1.0  •  © 2027 @skyf.vn",
            D2D_RECT_F {
                left: cw - 208.0,
                top: 20.0,
                right: cw - 24.0,
                bottom: 42.0,
            },
        );

        let btn_w = (cw - 48.0 - 40.0) / 6.0;
        let rec_red = brush(rt, 0.88, 0.16, 0.28, 1.0);
        let quick_labels = [
            ("Chụp vùng", 1u8),
            ("Quay Video", 2u8),
            ("Cuộn trang", 0u8),
            ("OCR / QR", 0u8),
            ("Ghim ảnh", 0u8),
            ("Thư mục", 0u8),
        ];
        for (i, (label, kind)) in quick_labels.into_iter().enumerate() {
            let left = 24.0 + i as f32 * (btn_w + 8.0);
            let r = D2D_RECT_F {
                left,
                top: 56.0,
                right: left + btn_w,
                bottom: 90.0,
            };
            let fill = match kind {
                1 => &accent,
                2 => &rec_red,
                _ => &btn_idle,
            };
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: r,
                    radiusX: 7.0,
                    radiusY: 7.0,
                },
                fill,
            );
            draw_text(
                rt,
                &state.gfx.font_btn,
                if kind > 0 { &on_accent } else { &fg_primary },
                label,
                D2D_RECT_F {
                    left: r.left,
                    top: r.top + 8.0,
                    right: r.right,
                    bottom: r.bottom,
                },
            );
        }

        draw_text(
            rt,
            &state.gfx.font_section,
            &accent,
            "TÍNH NĂNG & HÀNH VI CHỤP",
            D2D_RECT_F {
                left: 24.0,
                top: 106.0,
                right: 438.0,
                bottom: 126.0,
            },
        );

        let toggles = [
            (
                "Mở Preview & Edit sau khi chụp",
                "Vẽ Highlight xanh/đỏ, gõ phụ đề tiếng Việt, Blur, 1-2-3",
                state.settings.open_editor_after_capture,
            ),
            (
                "Nền Showcase (Bo góc + Đổ bóng)",
                "Bọc nền pastel hoặc trong suốt để khoe ảnh ấn tượng",
                state.settings.beautifier.enabled,
            ),
            (
                "Tự động Copy vào Clipboard",
                "Chụp/vẽ xong bấm Ctrl+V dán thẳng Zalo, Discord, Slack",
                state.settings.auto_copy_clipboard,
            ),
            (
                "Thả chuột là chốt vùng ngay",
                "Giữ Shift khi thả chuột nếu muốn căn chỉnh thêm",
                state.settings.instant_copy_on_release,
            ),
            (
                "Tự động lưu ảnh vào ổ đĩa",
                "Lưu thẳng vào Pictures\\skyfSnap không cần bấm Save",
                state.settings.auto_save,
            ),
            (
                "Ghi âm hệ thống khi quay Video",
                "Thu tiếng máy tính (WASAPI + AAC 128kbps) gọn nhẹ",
                state.settings.recording.record_audio,
            ),
            (
                "Hiện Toast preview góc phải",
                "Hiển thị thumbnail nhỏ 5 giây (khi tắt màn hình Editor)",
                state.settings.show_preview_toast,
            ),
            (
                "Khởi động cùng Windows",
                "Chạy nền khay hệ thống (~1.9 MB RAM), bấm PrintScreen là ăn",
                state.settings.launch_at_login,
            ),
        ];

        for (i, (title, desc, enabled)) in toggles.into_iter().enumerate() {
            let top = 132.0 + i as f32 * 52.0;
            let row_rect = D2D_RECT_F {
                left: 24.0,
                top,
                right: 438.0,
                bottom: top + 44.0,
            };
            let rr = D2D1_ROUNDED_RECT {
                rect: row_rect,
                radiusX: 8.0,
                radiusY: 8.0,
            };
            rt.FillRoundedRectangle(&rr, &card);
            rt.DrawRoundedRectangle(&rr, &border, 1.0, None);
            draw_text(
                rt,
                &state.gfx.font_body,
                &fg_primary,
                title,
                D2D_RECT_F {
                    left: 36.0,
                    top: top + 6.0,
                    right: 374.0,
                    bottom: top + 25.0,
                },
            );
            draw_text(
                rt,
                &state.gfx.font_sub,
                &muted,
                desc,
                D2D_RECT_F {
                    left: 36.0,
                    top: top + 24.0,
                    right: 374.0,
                    bottom: top + 44.0,
                },
            );

            let sw = D2D_RECT_F {
                left: 384.0,
                top: top + 12.0,
                right: 426.0,
                bottom: top + 34.0,
            };
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: sw,
                    radiusX: 11.0,
                    radiusY: 11.0,
                },
                if enabled { &green } else { &border },
            );
            let knob_x = if enabled {
                sw.right - 11.0
            } else {
                sw.left + 11.0
            };
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F {
                        x: knob_x,
                        y: (sw.top + sw.bottom) * 0.5,
                    },
                    radiusX: 8.0,
                    radiusY: 8.0,
                },
                &on_accent,
            );
        }

        let rx = 458.0;
        let r_right = cw - 24.0;

        let bg_header = format!(
            "MÀU NỀN SHOWCASE ({})",
            state.settings.beautifier.preset.display_name()
        );
        draw_text(
            rt,
            &state.gfx.font_section,
            &accent,
            &bg_header,
            D2D_RECT_F {
                left: rx,
                top: 106.0,
                right: r_right,
                bottom: 126.0,
            },
        );

        let swatch_w = (r_right - rx - 30.0) / 6.0;
        for (i, preset) in BackgroundPreset::ALL.into_iter().enumerate() {
            let left = rx + i as f32 * (swatch_w + 6.0);
            let r = D2D_RECT_F {
                left,
                top: 138.0,
                right: left + swatch_w,
                bottom: 172.0,
            };
            let rr = D2D1_ROUNDED_RECT {
                rect: r,
                radiusX: 7.0,
                radiusY: 7.0,
            };
            if preset.is_transparent() {
                rt.FillRoundedRectangle(&rr, &on_accent);
                let mid_x = (r.left + r.right) * 0.5;
                let mid_y = (r.top + r.bottom) * 0.5;
                let gray = brush(rt, 0.82, 0.86, 0.91, 1.0);
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: r.left + 3.0,
                        top: r.top + 3.0,
                        right: mid_x,
                        bottom: mid_y,
                    },
                    &gray,
                );
                rt.FillRectangle(
                    &D2D_RECT_F {
                        left: mid_x,
                        top: mid_y,
                        right: r.right - 3.0,
                        bottom: r.bottom - 3.0,
                    },
                    &gray,
                );
            } else {
                let (c0, _) = preset.gradient_stops();
                let sb = brush(
                    rt,
                    f32::from(c0.r) / 255.0,
                    f32::from(c0.g) / 255.0,
                    f32::from(c0.b) / 255.0,
                    1.0,
                );
                rt.FillRoundedRectangle(&rr, &sb);
            }
            if state.settings.beautifier.preset == preset {
                rt.DrawRoundedRectangle(&rr, &ring, 2.5, None);
            } else {
                rt.DrawRoundedRectangle(&rr, &border, 1.0, None);
            }
        }

        let pad_w = (r_right - rx - 12.0) / 3.0;
        for (i, (label, pad)) in [("Lề gọn", 28u32), ("Vừa (Chuẩn)", 48u32), ("Rộng", 72u32)]
            .into_iter()
            .enumerate()
        {
            let active = state.settings.beautifier.padding == pad;
            let left = rx + i as f32 * (pad_w + 6.0);
            let r = D2D_RECT_F {
                left,
                top: 182.0,
                right: left + pad_w,
                bottom: 210.0,
            };
            let rr = D2D1_ROUNDED_RECT {
                rect: r,
                radiusX: 7.0,
                radiusY: 7.0,
            };
            rt.FillRoundedRectangle(&rr, if active { &accent } else { &card });
            if !active {
                rt.DrawRoundedRectangle(&rr, &border, 1.0, None);
            }
            draw_text(
                rt,
                &state.gfx.font_btn,
                if active { &on_accent } else { &fg_primary },
                label,
                D2D_RECT_F {
                    left: r.left,
                    top: r.top + 5.0,
                    right: r.right,
                    bottom: r.bottom,
                },
            );
        }

        draw_text(
            rt,
            &state.gfx.font_section,
            &accent,
            "ĐỊNH DẠNG ẢNH MẶC ĐỊNH",
            D2D_RECT_F {
                left: rx,
                top: 230.0,
                right: r_right,
                bottom: 250.0,
            },
        );
        let rw = (r_right - rx - 12.0) / 3.0;
        for (i, (label, fmt)) in [
            ("PNG", ImageFormat::Png),
            ("WebP", ImageFormat::Webp),
            ("JPEG", ImageFormat::Jpeg),
        ]
        .into_iter()
        .enumerate()
        {
            let active = state.settings.default_format == fmt;
            let left = rx + i as f32 * (rw + 6.0);
            let r = D2D_RECT_F {
                left,
                top: 256.0,
                right: left + rw,
                bottom: 286.0,
            };
            let rr = D2D1_ROUNDED_RECT {
                rect: r,
                radiusX: 7.0,
                radiusY: 7.0,
            };
            rt.FillRoundedRectangle(&rr, if active { &accent } else { &card });
            if !active {
                rt.DrawRoundedRectangle(&rr, &border, 1.0, None);
            }
            draw_text(
                rt,
                &state.gfx.font_btn,
                if active { &on_accent } else { &fg_primary },
                label,
                D2D_RECT_F {
                    left: r.left,
                    top: r.top + 6.0,
                    right: r.right,
                    bottom: r.bottom,
                },
            );
        }

        draw_text(
            rt,
            &state.gfx.font_section,
            &accent,
            "CHẾ ĐỘ QUAY VIDEO (AUTO COPY FILE)",
            D2D_RECT_F {
                left: rx,
                top: 300.0,
                right: r_right,
                bottom: 320.0,
            },
        );
        for (i, (label, preset)) in [
            ("Chat MP4", VideoPreset::ChatMp4),
            ("60fps MP4", VideoPreset::Smooth60Mp4),
            ("GIF Gọn", VideoPreset::GifCompact),
        ]
        .into_iter()
        .enumerate()
        {
            let active = state.settings.recording.preset == preset;
            let left = rx + i as f32 * (rw + 6.0);
            let r = D2D_RECT_F {
                left,
                top: 326.0,
                right: left + rw,
                bottom: 356.0,
            };
            let rr = D2D1_ROUNDED_RECT {
                rect: r,
                radiusX: 7.0,
                radiusY: 7.0,
            };
            rt.FillRoundedRectangle(&rr, if active { &accent } else { &card });
            if !active {
                rt.DrawRoundedRectangle(&rr, &border, 1.0, None);
            }
            draw_text(
                rt,
                &state.gfx.font_btn,
                if active { &on_accent } else { &fg_primary },
                label,
                D2D_RECT_F {
                    left: r.left,
                    top: r.top + 6.0,
                    right: r.right,
                    bottom: r.bottom,
                },
            );
        }

        draw_text(
            rt,
            &state.gfx.font_section,
            &accent,
            "MỞ NHANH BẰNG 'ss'",
            D2D_RECT_F {
                left: rx,
                top: 370.0,
                right: r_right,
                bottom: 390.0,
            },
        );
        let alias_w = (r_right - rx - 8.0) / 2.0;
        let reg_r = D2D_RECT_F {
            left: rx,
            top: 396.0,
            right: rx + alias_w,
            bottom: 428.0,
        };
        let unreg_r = D2D_RECT_F {
            left: rx + alias_w + 8.0,
            top: 396.0,
            right: r_right,
            bottom: 428.0,
        };
        rt.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: reg_r,
                radiusX: 7.0,
                radiusY: 7.0,
            },
            &green,
        );
        draw_text(
            rt,
            &state.gfx.font_btn,
            &on_accent,
            "Đăng ký 'ss'",
            D2D_RECT_F {
                left: reg_r.left,
                top: reg_r.top + 7.0,
                right: reg_r.right,
                bottom: reg_r.bottom,
            },
        );
        rt.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: unreg_r,
                radiusX: 7.0,
                radiusY: 7.0,
            },
            &btn_idle,
        );
        draw_text(
            rt,
            &state.gfx.font_btn,
            &fg_primary,
            "Gỡ 'ss'",
            D2D_RECT_F {
                left: unreg_r.left,
                top: unreg_r.top + 7.0,
                right: unreg_r.right,
                bottom: unreg_r.bottom,
            },
        );

        let theme_r = D2D_RECT_F {
            left: rx,
            top: 438.0,
            right: r_right,
            bottom: 468.0,
        };
        let theme_rr = D2D1_ROUNDED_RECT {
            rect: theme_r,
            radiusX: 7.0,
            radiusY: 7.0,
        };
        rt.FillRoundedRectangle(&theme_rr, &card);
        rt.DrawRoundedRectangle(&theme_rr, &border, 1.0, None);
        let theme_label = if is_light {
            "Giao diện: Sáng (Light Mode)  •  Bấm để đổi"
        } else {
            "Giao diện: Tối (Dark Mode)  •  Bấm để đổi"
        };
        draw_text(
            rt,
            &state.gfx.font_btn,
            &fg_primary,
            theme_label,
            D2D_RECT_F {
                left: theme_r.left,
                top: theme_r.top + 6.0,
                right: theme_r.right,
                bottom: theme_r.bottom,
            },
        );

        let hk_card = D2D_RECT_F {
            left: rx,
            top: 478.0,
            right: r_right,
            bottom: 604.0,
        };
        let hk_rr = D2D1_ROUNDED_RECT {
            rect: hk_card,
            radiusX: 8.0,
            radiusY: 8.0,
        };
        rt.FillRoundedRectangle(&hk_rr, &card);
        rt.DrawRoundedRectangle(&hk_rr, &border, 1.0, None);

        for (i, (action, label)) in EDITABLE_HOTKEYS.into_iter().enumerate() {
            let y = 484.0 + i as f32 * 22.0;
            let editing = state.editing_hotkey == Some(i);
            if editing {
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: rx + 6.0,
                            top: y,
                            right: r_right - 6.0,
                            bottom: y + 20.0,
                        },
                        radiusX: 4.0,
                        radiusY: 4.0,
                    },
                    &accent,
                );
            }
            let current_hk = state
                .settings
                .hotkeys
                .iter()
                .find(|hk| {
                    hk.action == action
                        && !(action == AppAction::CaptureRegion && hk.key == KeyCode::PrintScreen)
                })
                .map(|hk| hk.format())
                .unwrap_or_else(|| "Chưa gán".to_string());
            let line = if editing {
                format!("{label}:  [Bấm tổ hợp phím mới...]")
            } else {
                format!("{current_hk:<15} →  {label} (bấm để đổi)")
            };
            draw_text(
                rt,
                &state.gfx.font_sub,
                if editing { &on_accent } else { &fg_primary },
                &line,
                D2D_RECT_F {
                    left: rx + 12.0,
                    top: y + 1.0,
                    right: r_right - 10.0,
                    bottom: y + 20.0,
                },
            );
        }

        let folder_label = format!("Thư mục lưu: {}", state.settings.save_dir.display());
        draw_text(
            rt,
            &state.gfx.font_sub,
            &muted,
            &folder_label,
            D2D_RECT_F {
                left: 24.0,
                top: 614.0,
                right: cw - 24.0,
                bottom: 638.0,
            },
        );

        let status_y = ch - 34.0;
        rt.FillRectangle(
            &D2D_RECT_F {
                left: 0.0,
                top: status_y,
                right: cw,
                bottom: ch,
            },
            &card,
        );
        rt.DrawLine(
            D2D_POINT_2F {
                x: 0.0,
                y: status_y,
            },
            D2D_POINT_2F { x: cw, y: status_y },
            &border,
            1.0,
            None,
        );
        draw_text(
            rt,
            &state.gfx.font_sub,
            &accent,
            &state.status,
            D2D_RECT_F {
                left: 24.0,
                top: status_y + 8.0,
                right: cw - 24.0,
                bottom: ch,
            },
        );

        let _ = rt.EndDraw(None, None);
    }
}

fn brush(rt: &ID2D1RenderTarget, r: f32, g: f32, b: f32, a: f32) -> ID2D1SolidColorBrush {
    unsafe { rt.CreateSolidColorBrush(&D2D1_COLOR_F { r, g, b, a }, None) }
        .expect("D2D brush creation failed")
}

unsafe fn draw_text(
    rt: &ID2D1RenderTarget,
    font: &IDWriteTextFormat,
    brush: &ID2D1SolidColorBrush,
    text: &str,
    rect: D2D_RECT_F,
) {
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        rt.DrawText(
            &wide,
            font,
            &rect,
            brush,
            windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_NONE,
            DWRITE_MEASURING_MODE_NATURAL,
        );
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
