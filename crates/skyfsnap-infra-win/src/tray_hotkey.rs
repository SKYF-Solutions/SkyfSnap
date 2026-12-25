//! Native Windows System Tray icon, popup menu, global hotkeys, and Win32 message loop.

use skyfsnap_domain::i18n::tr;
use skyfsnap_domain::tf;
use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::Mutex;

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::system::{ActionCallback, TrayHostPort};
use skyfsnap_domain::action::AppAction;
use skyfsnap_domain::hotkey::{HotkeyBinding, KeyCode, Modifiers};
use skyfsnap_domain::settings::AppSettings;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP, HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetStartupInfoW, STARTF_USESHOWWINDOW, STARTUPINFOW};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL,
    MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, VK_CONTROL, VK_F1, VK_F10, VK_F11, VK_F12, VK_F2, VK_F3,
    VK_F4, VK_F5, VK_F6, VK_F7, VK_F8, VK_F9, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_SNAPSHOT,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallNextHookEx, CreateIconIndirect, CreatePopupMenu, CreateWindowExW,
    DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, FindWindowW,
    GetCursorPos, GetMessageW, IsWindow, PostMessageW, PostQuitMessage, RegisterClassW,
    RegisterWindowMessageW, SendMessageTimeoutW, SetForegroundWindow, SetWindowsHookExW,
    ShowWindow, TrackPopupMenu, TranslateMessage, UnhookWindowsHookEx, UnregisterClassW, HHOOK,
    HICON, HMENU, ICONINFO, KBDLLHOOKSTRUCT, MF_SEPARATOR, MF_STRING, MSG, SMTO_NORMAL, SW_HIDE,
    SW_SHOW, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, WH_KEYBOARD_LL, WM_APP, WM_COMMAND,
    WM_DESTROY, WM_HOTKEY, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONUP, WM_RBUTTONUP, WM_SYSKEYDOWN,
    WM_SYSKEYUP, WNDCLASSW, WS_OVERLAPPED,
};

use crate::encode_wide;
use crate::load_app_icon;
use crate::single_instance::{DEFAULT_WINDOW_CLASS, WM_APP_TRIGGER_ACTION};

const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
/// Asks the tray thread (sole owner of global hotkeys) to apply `HOTKEY_RELOAD.pending`.
const WM_APP_RELOAD_HOTKEYS: u32 = WM_APP + 102;
const TRAY_UID: u32 = 1;

const MENU_CAPTURE_REGION: usize = 1001;
const MENU_CAPTURE_LAST: usize = 1008;
const MENU_CAPTURE_FULL: usize = 1002;
const MENU_RECORD_REGION: usize = 1003;
const MENU_PIN_CLIPBOARD: usize = 1004;
const MENU_OCR_REGION: usize = 1005;
const MENU_CAPTURE_SCROLL: usize = 1009;
const MENU_SETTINGS: usize = 1006;
const MENU_QUIT: usize = 1007;
const MENU_UPDATE: usize = 1010;

struct EventLoopState<'a> {
    taskbar_created_msg: u32,
    tray_icon: HICON,
    on_action: ActionCallback<'a>,
}

thread_local! {
    static ACTIVE_STATE: RefCell<Option<*mut EventLoopState<'static>>> = const { RefCell::new(None) };
    static ACTIVE_HOTKEYS: RefCell<Option<HotkeyRegistration>> = const { RefCell::new(None) };
}

struct HotkeyReload {
    pending: Option<Vec<HotkeyBinding>>,
    failed: Vec<HotkeyBinding>,
}

static HOTKEY_RELOAD: Mutex<HotkeyReload> = Mutex::new(HotkeyReload {
    pending: None,
    failed: Vec::new(),
});

/// Target window & action code for the ultra-lightweight `WH_KEYBOARD_LL` PrintScreen interceptor
/// (prevents Windows 11 Snipping Tool from hijacking `PrintScreen` without modifying user Registry).
static PRTSC_TARGET_HWND: AtomicIsize = AtomicIsize::new(0);
static PRTSC_ACTION_CODE: AtomicU32 = AtomicU32::new(0);

pub struct Win32TrayHost {
    window_class: String,
    enable_tray_icon: bool,
    enable_hotkeys: bool,
}

impl Win32TrayHost {
    pub fn new() -> Self {
        Self {
            window_class: DEFAULT_WINDOW_CLASS.to_string(),
            enable_tray_icon: true,
            enable_hotkeys: true,
        }
    }

    /// Headless-safe constructor used by OS IPC contract tests (skips real tray icon & hotkeys).
    pub fn headless_for_test(window_class: impl Into<String>) -> Self {
        Self {
            window_class: window_class.into(),
            enable_tray_icon: false,
            enable_hotkeys: false,
        }
    }

    /// Like `headless_for_test`, but registers real global hotkeys.
    pub fn headless_with_hotkeys_for_test(window_class: impl Into<String>) -> Self {
        Self {
            enable_hotkeys: true,
            ..Self::headless_for_test(window_class)
        }
    }

    /// Replace the running instance's global hotkeys without a restart.
    /// Returns the bindings the OS refused (typically already owned by another app).
    pub fn reload_hotkeys(
        window_class: &str,
        hotkeys: &[HotkeyBinding],
    ) -> AppResult<Vec<HotkeyBinding>> {
        let class_wide = encode_wide(window_class);
        // SAFETY: `class_wide` is NUL-terminated UTF-16 for the duration of the call.
        let hwnd =
            unsafe { FindWindowW(PCWSTR(class_wide.as_ptr()), PCWSTR::null()) }.unwrap_or_default();
        if hwnd.0.is_null() {
            return Err(ApplicationError::TrayHost(
                tr(
                    "không tìm thấy tiến trình nền của skyfSnap",
                    "the skyfSnap background process was not found",
                )
                .to_string(),
            ));
        }
        lock_reload().pending = Some(hotkeys.to_vec());
        let mut processed = 0usize;
        // SAFETY: `processed` outlives this synchronous call; no pointers travel in the message.
        let sent = unsafe {
            SendMessageTimeoutW(
                hwnd,
                WM_APP_RELOAD_HOTKEYS,
                WPARAM(0),
                LPARAM(0),
                SMTO_NORMAL,
                3000,
                Some(&mut processed),
            )
        };
        let mut slot = lock_reload();
        // Dropping an unconsumed request turns a late delivery into a no-op.
        slot.pending = None;
        if sent.0 == 0 || processed != 1 {
            return Err(ApplicationError::TrayHost(
                tr(
                    "tiến trình nền không phản hồi khi đổi phím tắt",
                    "the background process did not respond to the shortcut change",
                )
                .to_string(),
            ));
        }
        Ok(std::mem::take(&mut slot.failed))
    }
}

impl Default for Win32TrayHost {
    fn default() -> Self {
        Self::new()
    }
}

impl TrayHostPort for Win32TrayHost {
    fn run_event_loop(
        &self,
        settings: &AppSettings,
        initial_action: Option<AppAction>,
        on_action: ActionCallback<'_>,
    ) -> AppResult<()> {
        let class_wide = encode_wide(&self.window_class);
        let title_wide = encode_wide("skyfSnap");

        // SAFETY: `GetModuleHandleW(None)` retrieves the current executable's HMODULE.
        let hmodule = unsafe { GetModuleHandleW(None) }
            .map_err(|e| ApplicationError::TrayHost(format!("GetModuleHandleW failed: {e}")))?;
        let hinstance = HINSTANCE(hmodule.0);

        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: hinstance,
            lpszClassName: PCWSTR(class_wide.as_ptr()),
            ..Default::default()
        };
        // SAFETY: `wc` holds valid function pointer and NUL-terminated class name.
        let atom = unsafe { RegisterClassW(&wc) };
        if atom == 0 {
            return Err(ApplicationError::TrayHost(format!(
                "RegisterClassW failed for '{}'",
                self.window_class
            )));
        }

        let _class_guard = ClassGuard {
            class_wide: class_wide.clone(),
            hinstance,
        };

        // SAFETY: Creating a hidden top-level overlapped window for tray, hotkeys, and IPC.
        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                PCWSTR(class_wide.as_ptr()),
                PCWSTR(title_wide.as_ptr()),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                None,
                None,
                hinstance,
                None,
            )
        }
        .map_err(|e| ApplicationError::TrayHost(format!("CreateWindowExW failed: {e}")))?;

        let _window_guard = WindowGuard(hwnd);
        consume_hidden_startup_flag(hwnd);

        let embedded_icon = if self.enable_tray_icon {
            load_app_icon(hinstance, 32)
        } else {
            HICON::default()
        };
        let icon_guard = if self.enable_tray_icon && embedded_icon.is_invalid() {
            Some(OwnedIcon(create_procedural_tray_icon()?))
        } else {
            None
        };
        let tray_icon = if !embedded_icon.is_invalid() {
            embedded_icon
        } else {
            icon_guard.as_ref().map_or(HICON::default(), |g| g.0)
        };

        let _tray_guard = if self.enable_tray_icon {
            add_tray_icon(hwnd, tray_icon)?;
            Some(TrayIconGuard(hwnd))
        } else {
            None
        };

        let _hotkey_guard = HotkeySlotGuard;
        if self.enable_hotkeys {
            let (registration, failed) =
                HotkeyRegistration::register(hwnd, hinstance, &settings.hotkeys);
            ACTIVE_HOTKEYS.with(|slot| *slot.borrow_mut() = Some(registration));
            if self.enable_tray_icon && !failed.is_empty() {
                let chords: Vec<String> = failed.iter().map(HotkeyBinding::format).collect();
                crate::toast_window::show_status_toast(
                    tr(
                        "Phím tắt đang bị ứng dụng khác dùng",
                        "Shortcut used by another app",
                    ),
                    &tf!(
                        "{} — đổi phím khác trong Cài đặt.",
                        "{}: choose another one in Settings.",
                        chords.join(", ")
                    ),
                    None,
                );
            }
        }

        let taskbar_msg_wide = encode_wide("TaskbarCreated");
        // SAFETY: `taskbar_msg_wide` is NUL-terminated UTF-16.
        let taskbar_created_msg =
            unsafe { RegisterWindowMessageW(PCWSTR(taskbar_msg_wide.as_ptr())) };

        let mut state = EventLoopState {
            taskbar_created_msg,
            tray_icon,
            on_action,
        };

        // Bind thread-local pointer strictly for the duration of the synchronous message loop.
        // SAFETY: `state` lives on this stack frame and is cleared by `_state_guard` on return.
        let state_ptr = (&mut state as *mut EventLoopState<'_>).cast::<EventLoopState<'static>>();
        ACTIVE_STATE.with(|slot| *slot.borrow_mut() = Some(state_ptr));
        let _state_guard = StateSlotGuard;

        if let Some(init) = initial_action {
            // SAFETY: Posting initial action to our own newly created window.
            let _ = unsafe {
                PostMessageW(
                    hwnd,
                    WM_APP_TRIGGER_ACTION,
                    WPARAM(init as usize),
                    LPARAM(0),
                )
            };
        }

        let mut msg = MSG::default();
        // SAFETY: Standard Win32 message loop for the current thread.
        unsafe {
            // The capture screen runs its own loop on this thread and also ends it with `WM_QUIT`.
            // Only the end of the tray window may end the app.
            while IsWindow(hwnd).as_bool() {
                match GetMessageW(&mut msg, None, 0, 0).0 {
                    0 => {}
                    -1 => break,
                    _ => {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
        }

        Ok(())
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_APP_RELOAD_HOTKEYS {
        return LRESULT(isize::from(apply_pending_hotkeys(hwnd)));
    }

    let handled = ACTIVE_STATE.with(|slot| {
        let Some(ptr) = *slot.borrow() else {
            return false;
        };
        // SAFETY: Pointer is valid for the active `run_event_loop` stack frame on this thread.
        let state = unsafe { &mut *ptr };

        if msg == state.taskbar_created_msg && state.taskbar_created_msg != 0 {
            let _ = add_tray_icon(hwnd, state.tray_icon);
            return true;
        }

        match msg {
            WM_HOTKEY => {
                let id = wparam.0 as i32;
                // Look up first: the borrow must end before the (possibly modal) action runs.
                let action = active_hotkey(|h| h.id == id).map(|h| h.action);
                if let Some(action) = action {
                    dispatch_action(hwnd, state, action);
                }
                true
            }
            WM_APP_TRIGGER_ACTION => {
                if let Some(action) = AppAction::from_u32(wparam.0 as u32) {
                    dispatch_action(hwnd, state, action);
                }
                true
            }
            WM_TRAY_CALLBACK => {
                match lparam.0 as u32 {
                    WM_LBUTTONUP => dispatch_action(hwnd, state, AppAction::CaptureRegion),
                    WM_RBUTTONUP => show_tray_context_menu(hwnd),
                    _ => {}
                }
                true
            }
            WM_COMMAND => {
                let cmd = wparam.0 & 0xFFFF;
                let action = match cmd {
                    MENU_CAPTURE_REGION => Some(AppAction::CaptureRegion),
                    MENU_CAPTURE_LAST => Some(AppAction::CaptureLastRegion),
                    MENU_CAPTURE_FULL => Some(AppAction::CaptureFullscreen),
                    MENU_RECORD_REGION => Some(AppAction::RecordRegion),
                    MENU_PIN_CLIPBOARD => Some(AppAction::PinClipboard),
                    MENU_OCR_REGION => Some(AppAction::OcrRegion),
                    MENU_CAPTURE_SCROLL => Some(AppAction::CaptureScrolling),
                    MENU_SETTINGS => Some(AppAction::OpenSettings),
                    MENU_UPDATE => Some(AppAction::CheckUpdates),
                    MENU_QUIT => Some(AppAction::Quit),
                    _ => None,
                };
                if let Some(act) = action {
                    dispatch_action(hwnd, state, act);
                }
                true
            }
            WM_DESTROY => {
                // SAFETY: Terminates the current thread's message loop cleanly.
                unsafe { PostQuitMessage(0) };
                true
            }
            _ => false,
        }
    });

    if handled {
        LRESULT(0)
    } else {
        // SAFETY: Delegate unhandled messages to Windows default procedure.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

fn dispatch_action(hwnd: HWND, state: &mut EventLoopState<'_>, action: AppAction) {
    (state.on_action)(action);
    if action == AppAction::Quit {
        // SAFETY: Requests window teardown and exits the Win32 message loop.
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

fn show_tray_context_menu(hwnd: HWND) {
    // SAFETY: Creates and shows a transient Win32 popup menu anchored at the cursor.
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let _guard = MenuGuard(menu);

        append_menu_item(
            menu,
            MENU_CAPTURE_REGION,
            &menu_label(tr("Chụp vùng", "Capture Region"), AppAction::CaptureRegion),
        );
        append_menu_item(
            menu,
            MENU_CAPTURE_LAST,
            &menu_label(
                tr("Chụp lại vùng cũ", "Capture Last Region"),
                AppAction::CaptureLastRegion,
            ),
        );
        append_menu_item(
            menu,
            MENU_CAPTURE_FULL,
            &menu_label(
                tr("Chụp toàn màn hình", "Capture Fullscreen"),
                AppAction::CaptureFullscreen,
            ),
        );
        append_menu_item(
            menu,
            MENU_RECORD_REGION,
            &menu_label(
                tr("Quay video / GIF", "Record Video / GIF"),
                AppAction::RecordRegion,
            ),
        );
        append_menu_item(
            menu,
            MENU_CAPTURE_SCROLL,
            &menu_label(
                tr("Chụp cuộn trang", "Scrolling Capture"),
                AppAction::CaptureScrolling,
            ),
        );
        append_menu_item(
            menu,
            MENU_PIN_CLIPBOARD,
            &menu_label(
                tr("Ghim ảnh từ clipboard", "Pin Clipboard"),
                AppAction::PinClipboard,
            ),
        );
        append_menu_item(
            menu,
            MENU_OCR_REGION,
            &menu_label(
                tr("Đọc chữ, quét QR", "Quick OCR / QR"),
                AppAction::OcrRegion,
            ),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let update = match crate::update_check::known_update() {
            Some(v) => tf!("Tải bản mới {v}", "Get version {v}"),
            None => tr("Kiểm tra bản mới", "Check for updates").to_string(),
        };
        append_menu_item(menu, MENU_UPDATE, &update);
        append_menu_item(menu, MENU_SETTINGS, tr("Cài đặt...", "Settings..."));
        append_menu_item(menu, MENU_QUIT, tr("Thoát SkyfSnap", "Quit SkyfSnap"));

        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_ok() {
            let _ = SetForegroundWindow(hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                hwnd,
                None,
            );
        }
    }
}

unsafe fn append_menu_item(menu: HMENU, id: usize, label: &str) {
    let wide = encode_wide(label);
    // SAFETY: Caller guarantees `menu` is valid and `wide` is NUL-terminated UTF-16.
    let _ = unsafe { AppendMenuW(menu, MF_STRING, id, PCWSTR(wide.as_ptr())) };
}

fn add_tray_icon(hwnd: HWND, icon: HICON) -> AppResult<()> {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_UID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY_CALLBACK,
        hIcon: icon,
        ..Default::default()
    };
    let tip = "skyfSnap (ss) — Ready";
    for (dst, src) in nid.szTip.iter_mut().zip(tip.encode_utf16()) {
        *dst = src;
    }
    // SAFETY: `nid` is properly initialized with `cbSize` matching the struct layout.
    let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) };
    if !ok.as_bool() {
        return Err(ApplicationError::TrayHost(
            "Shell_NotifyIconW(NIM_ADD) failed".to_string(),
        ));
    }
    Ok(())
}

/// Generate a crisp 32x32 procedural tray icon (cyan rounded camera/crosshair emblem) in memory.
/// Zero external `.ico` files required.
fn create_procedural_tray_icon() -> AppResult<HICON> {
    const SIZE: i32 = 32;
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE,
            biHeight: -SIZE, // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
    // SAFETY: `CreateDIBSection` allocates a 32x32 BGRA pixel buffer owned by `color_bmp`.
    let color_bmp: HBITMAP =
        unsafe { CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) }
            .map_err(|e| ApplicationError::TrayHost(format!("CreateDIBSection failed: {e}")))?;
    let _color_guard = GdiObjGuard(HGDIOBJ(color_bmp.0));

    if bits.is_null() {
        return Err(ApplicationError::TrayHost(
            "CreateDIBSection returned null pixel buffer".to_string(),
        ));
    }

    // SAFETY: `bits` points to `SIZE * SIZE * 4` writable bytes allocated by `CreateDIBSection`.
    let pixels =
        unsafe { std::slice::from_raw_parts_mut(bits.cast::<u8>(), (SIZE * SIZE * 4) as usize) };

    for y in 0..SIZE {
        for x in 0..SIZE {
            let idx = ((y * SIZE + x) * 4) as usize;
            let dx = x - 16;
            let dy = y - 16;
            let dist_sq = dx * dx + dy * dy;

            // Rounded cyan badge with crisp white viewfinder corners & center lens dot.
            let in_badge = (2..=29).contains(&x)
                && (2..=29).contains(&y)
                && !(!(6..=25).contains(&x) && !(6..=25).contains(&y) && dist_sq > 235);
            let on_frame = (x == 7 || x == 8 || x == 23 || x == 24) && (7..=24).contains(&y)
                || (y == 7 || y == 8 || y == 23 || y == 24) && (7..=24).contains(&x);
            let is_corner_cut = (12..=19).contains(&x) || (12..=19).contains(&y);
            let is_lens = dist_sq <= 14;

            let (b, g, r, a) = if !in_badge {
                (0, 0, 0, 0)
            } else if is_lens || (on_frame && !is_corner_cut) {
                (255, 255, 255, 255)
            } else {
                // Deep sky cyan gradient
                let t = (y as u32 * 50 / SIZE as u32) as u8;
                (
                    235u8.saturating_sub(t / 2),
                    165u8.saturating_sub(t),
                    15,
                    255,
                )
            };

            pixels[idx] = b;
            pixels[idx + 1] = g;
            pixels[idx + 2] = r;
            pixels[idx + 3] = a;
        }
    }

    // SAFETY: Creating a monochrome mask bitmap matching 32x32 icon dimensions.
    let mask_bmp = unsafe { CreateBitmap(SIZE, SIZE, 1, 1, None) };
    let _mask_guard = GdiObjGuard(HGDIOBJ(mask_bmp.0));

    let info = ICONINFO {
        fIcon: true.into(),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask_bmp,
        hbmColor: color_bmp,
    };
    // SAFETY: `info` references valid color and mask bitmaps; `CreateIconIndirect` copies them.
    unsafe { CreateIconIndirect(&info) }
        .map_err(|e| ApplicationError::TrayHost(format!("CreateIconIndirect failed: {e}")))
}

fn register_win32_hotkey(hwnd: HWND, binding: &HotkeyBinding) -> bool {
    let mut mods = MOD_NOREPEAT;
    if binding.modifiers.contains(Modifiers::CTRL) {
        mods |= MOD_CONTROL;
    }
    if binding.modifiers.contains(Modifiers::ALT) {
        mods |= MOD_ALT;
    }
    if binding.modifiers.contains(Modifiers::SHIFT) {
        mods |= MOD_SHIFT;
    }
    if binding.modifiers.contains(Modifiers::SUPER) {
        mods |= MOD_WIN;
    }
    let vk = map_keycode_to_vk(binding.key);
    // SAFETY: `hwnd` is a valid window owned by the calling thread.
    unsafe { RegisterHotKey(hwnd, binding.id, HOT_KEY_MODIFIERS(mods.0), vk) }.is_ok()
}

fn map_keycode_to_vk(key: KeyCode) -> u32 {
    match key {
        KeyCode::PrintScreen => u32::from(VK_SNAPSHOT.0),
        KeyCode::F1 => u32::from(VK_F1.0),
        KeyCode::F2 => u32::from(VK_F2.0),
        KeyCode::F3 => u32::from(VK_F3.0),
        KeyCode::F4 => u32::from(VK_F4.0),
        KeyCode::F5 => u32::from(VK_F5.0),
        KeyCode::F6 => u32::from(VK_F6.0),
        KeyCode::F7 => u32::from(VK_F7.0),
        KeyCode::F8 => u32::from(VK_F8.0),
        KeyCode::F9 => u32::from(VK_F9.0),
        KeyCode::F10 => u32::from(VK_F10.0),
        KeyCode::F11 => u32::from(VK_F11.0),
        KeyCode::F12 => u32::from(VK_F12.0),
        KeyCode::Letter(c) => u32::from(c.to_ascii_uppercase() as u8),
        KeyCode::Digit(c) => u32::from(c as u8),
    }
}

/// When a launcher starts us hidden, Windows overrides the process's first `ShowWindow` with that
/// flag, which would make the first Settings or capture window invisible. Spend it here on the
/// message window, which must stay hidden anyway.
fn consume_hidden_startup_flag(hwnd: HWND) {
    let mut info = STARTUPINFOW::default();
    // SAFETY: `info` is a valid out-structure and `hwnd` is our own window.
    unsafe {
        GetStartupInfoW(&mut info);
        if info.dwFlags.contains(STARTF_USESHOWWINDOW) && i32::from(info.wShowWindow) == SW_HIDE.0 {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

fn lock_reload() -> std::sync::MutexGuard<'static, HotkeyReload> {
    HOTKEY_RELOAD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Runs on the tray thread. Returns `false` if there is nothing to apply.
fn apply_pending_hotkeys(hwnd: HWND) -> bool {
    let Some(bindings) = lock_reload().pending.take() else {
        return false;
    };
    let failed = ACTIVE_HOTKEYS.with(|slot| {
        let mut slot = slot.borrow_mut();
        let hinstance = slot.as_ref()?.hinstance;
        // Release the old chords first so unchanged ones can be registered again.
        *slot = None;
        let (registration, failed) = HotkeyRegistration::register(hwnd, hinstance, &bindings);
        *slot = Some(registration);
        Some(failed)
    });
    let Some(failed) = failed else {
        return false;
    };
    lock_reload().failed = failed;
    true
}

fn active_hotkey(pred: impl Fn(&HotkeyBinding) -> bool) -> Option<HotkeyBinding> {
    ACTIVE_HOTKEYS.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(|r| r.bindings.iter().copied().find(|h| pred(h)))
    })
}

/// Tray menu label showing the shortcut that is really active right now.
fn menu_label(text: &str, action: AppAction) -> String {
    match active_hotkey(|h| h.action == action) {
        Some(hk) => format!("{text}\t{}", hk.format()),
        None => text.to_string(),
    }
}

/// Global hotkeys currently owned by the tray thread; dropping it releases all of them.
struct HotkeyRegistration {
    hinstance: HINSTANCE,
    bindings: Vec<HotkeyBinding>,
    _prtsc_hook: Option<KeyboardHookGuard>,
    _hotkeys: HotkeyGuard,
}

impl HotkeyRegistration {
    fn register(
        hwnd: HWND,
        hinstance: HINSTANCE,
        requested: &[HotkeyBinding],
    ) -> (Self, Vec<HotkeyBinding>) {
        let mut bindings = Vec::with_capacity(requested.len());
        let mut failed = Vec::new();
        let mut ids = Vec::new();
        let mut prtsc_hook = None;
        for hk in requested {
            if hk.key == KeyCode::PrintScreen && hk.modifiers.is_empty() {
                PRTSC_TARGET_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
                PRTSC_ACTION_CODE.store(hk.action as u32, Ordering::SeqCst);
                // SAFETY: Registers thread-pumped low-level keyboard hook; removed by RAII guard.
                if let Ok(hhook) =
                    unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(prtsc_ll_hook), hinstance, 0) }
                {
                    prtsc_hook = Some(KeyboardHookGuard(hhook));
                    bindings.push(*hk);
                    continue;
                }
            }
            if register_win32_hotkey(hwnd, hk) {
                ids.push(hk.id);
                bindings.push(*hk);
            } else {
                failed.push(*hk);
            }
        }
        let registration = Self {
            hinstance,
            bindings,
            _prtsc_hook: prtsc_hook,
            _hotkeys: HotkeyGuard { hwnd, ids },
        };
        (registration, failed)
    }
}

// --- RAII Guards ensuring 0 handle/GDI/hotkey leaks on exit or error ---

struct StateSlotGuard;
impl Drop for StateSlotGuard {
    fn drop(&mut self) {
        ACTIVE_STATE.with(|slot| *slot.borrow_mut() = None);
    }
}

struct HotkeySlotGuard;
impl Drop for HotkeySlotGuard {
    fn drop(&mut self) {
        ACTIVE_HOTKEYS.with(|slot| *slot.borrow_mut() = None);
    }
}

struct OwnedIcon(HICON);
impl Drop for OwnedIcon {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: Icon created via `CreateIconIndirect`.
            let _ = unsafe { DestroyIcon(self.0) };
        }
    }
}

struct GdiObjGuard(HGDIOBJ);
impl Drop for GdiObjGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: GDI object owned exclusively by this guard.
            let _ = unsafe { DeleteObject(self.0) };
        }
    }
}

struct MenuGuard(HMENU);
impl Drop for MenuGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: Popup menu created via `CreatePopupMenu`.
            let _ = unsafe { DestroyMenu(self.0) };
        }
    }
}

struct TrayIconGuard(HWND);
impl Drop for TrayIconGuard {
    fn drop(&mut self) {
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.0,
            uID: TRAY_UID,
            ..Default::default()
        };
        // SAFETY: Removes the tray icon registered by `add_tray_icon`.
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
    }
}

struct HotkeyGuard {
    hwnd: HWND,
    ids: Vec<i32>,
}
impl Drop for HotkeyGuard {
    fn drop(&mut self) {
        for &id in &self.ids {
            // SAFETY: Unregisters hotkey previously bound to `self.hwnd`.
            let _ = unsafe { UnregisterHotKey(self.hwnd, id) };
        }
    }
}

struct KeyboardHookGuard(HHOOK);
impl Drop for KeyboardHookGuard {
    fn drop(&mut self) {
        PRTSC_TARGET_HWND.store(0, Ordering::SeqCst);
        PRTSC_ACTION_CODE.store(0, Ordering::SeqCst);
        if !self.0.is_invalid() {
            // SAFETY: Unhooks low-level keyboard hook created by `SetWindowsHookExW`.
            let _ = unsafe { UnhookWindowsHookEx(self.0) };
        }
    }
}

/// Ultra-lightweight low-level keyboard hook that ONLY intercepts bare `PrintScreen` (`VK_SNAPSHOT`)
/// so Windows 11 Snipping Tool cannot steal it, while passing every other key through untouched.
unsafe extern "system" fn prtsc_ll_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: `lparam` points to `KBDLLHOOKSTRUCT` when `code >= 0` in `WH_KEYBOARD_LL`.
        let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        if kb.vkCode == u32::from(VK_SNAPSHOT.0) {
            let any_modifier = is_async_down(i32::from(VK_CONTROL.0))
                || is_async_down(i32::from(VK_MENU.0))
                || is_async_down(i32::from(VK_SHIFT.0))
                || is_async_down(i32::from(VK_LWIN.0))
                || is_async_down(i32::from(VK_RWIN.0));
            if !any_modifier {
                let msg = wparam.0 as u32;
                if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
                    let target = PRTSC_TARGET_HWND.load(Ordering::SeqCst);
                    let action = PRTSC_ACTION_CODE.load(Ordering::SeqCst);
                    if target != 0 && action != 0 {
                        // SAFETY: Posts non-blocking trigger message to our tray window.
                        let _ = unsafe {
                            PostMessageW(
                                HWND(target as *mut _),
                                WM_APP_TRIGGER_ACTION,
                                WPARAM(action as usize),
                                LPARAM(0),
                            )
                        };
                    }
                    // Swallow keydown so Windows 11 Snipping Tool never activates.
                    return LRESULT(1);
                }
                if msg == WM_KEYUP || msg == WM_SYSKEYUP {
                    // Swallow keyup as well (Win11 Shell listens on keyup too).
                    return LRESULT(1);
                }
            }
        }
    }
    // SAFETY: Pass all other keys through immediately with zero overhead.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn is_async_down(vk: i32) -> bool {
    // SAFETY: Queries asynchronous modifier key state.
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

struct WindowGuard(HWND);
impl Drop for WindowGuard {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            // SAFETY: Destroys hidden message window if not already destroyed by `WM_DESTROY`.
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }
}

struct ClassGuard {
    class_wide: Vec<u16>,
    hinstance: HINSTANCE,
}
impl Drop for ClassGuard {
    fn drop(&mut self) {
        // SAFETY: Unregisters window class after window destruction.
        let _ = unsafe { UnregisterClassW(PCWSTR(self.class_wide.as_ptr()), self.hinstance) };
    }
}
