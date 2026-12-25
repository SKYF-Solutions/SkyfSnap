//! Layout and Direct2D painting for the Settings window.
//!
//! `layout` is the single source of control geometry: input handling and painting both read it.
//! Visual language comes from the app icon: cyan-to-indigo gradient, and viewfinder corners that
//! frame whatever is currently selected.

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_domain::action::AppAction;
use skyfsnap_domain::beautifier::BackgroundPreset;
use skyfsnap_domain::hotkey::{HotkeyBinding, KeyCode};
use skyfsnap_domain::i18n::{tr, LanguageChoice};
use skyfsnap_domain::recording::VideoPreset;
use skyfsnap_domain::settings::{AppSettings, AppTheme, ImageFormat};
use skyfsnap_domain::tf;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{BOOL, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Brush, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1LinearGradientBrush,
    ID2D1SolidColorBrush, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_METRICS,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows_numerics_shim::translation;

use crate::backdrop_d2d::{backdrop_brush, paint_shadow};
use crate::settings_d2d::{hotkey_name, ControlHit, Page, SettingsState, EDITABLE_HOTKEYS};

const SIDEBAR_W: f32 = 196.0;
const BODY_TOP: f32 = 92.0;
const ROW_H: f32 = 54.0;
const HOTKEY_ROW_H: f32 = 50.0;
const HOTKEY_TOP: f32 = 178.0;
const SYSTEM_ROW_H: f32 = 62.0;
const VIDEO_TOGGLES_TOP: f32 = 246.0;
/// Pixel size of the pretend screenshot fed to the real Showcase sizing rules.
const SAMPLE: (u32, u32) = (760, 440);

mod windows_numerics_shim {
    use windows::Foundation::Numerics::Matrix3x2;
    pub fn translation(y: f32) -> Matrix3x2 {
        Matrix3x2 {
            M11: 1.0,
            M12: 0.0,
            M21: 0.0,
            M22: 1.0,
            M31: 0.0,
            M32: y,
        }
    }
}

pub(crate) const fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}

pub(crate) fn inset(r: D2D_RECT_F, d: f32) -> D2D_RECT_F {
    rect(r.left + d, r.top + d, r.right - d, r.bottom - d)
}

// --- Layout -------------------------------------------------------------------------------------

const CAPTURE_TOGGLES: [ControlHit; 5] = [
    ControlHit::ToggleOpenEditor,
    ControlHit::ToggleAutoCopy,
    ControlHit::ToggleInstantRelease,
    ControlHit::ToggleAutoSave,
    ControlHit::TogglePreviewToast,
];
const VIDEO_TOGGLES: [ControlHit; 3] = [
    ControlHit::ToggleRecordAudio,
    ControlHit::ToggleShowCursor,
    ControlHit::ToggleCopyVideoFile,
];
/// Every switch in the window; the index is its animation slot.
const TOGGLES: [ControlHit; 11] = [
    ControlHit::ToggleOpenEditor,
    ControlHit::ToggleAutoCopy,
    ControlHit::ToggleInstantRelease,
    ControlHit::ToggleAutoSave,
    ControlHit::TogglePreviewToast,
    ControlHit::ToggleRecordAudio,
    ControlHit::ToggleShowCursor,
    ControlHit::ToggleCopyVideoFile,
    ControlHit::ToggleBeautifier,
    ControlHit::ToggleLaunchAtLogin,
    ControlHit::ToggleCheckUpdates,
];
const FORMATS: [(ImageFormat, &str); 3] = [
    (ImageFormat::Png, "PNG"),
    (ImageFormat::Webp, "WebP"),
    (ImageFormat::Jpeg, "JPEG"),
];
const PADS: [u32; 3] = [28, 48, 72];
const THEMES: [AppTheme; 2] = [AppTheme::Light, AppTheme::Dark];
const LANGUAGES: [LanguageChoice; 2] = [LanguageChoice::Vietnamese, LanguageChoice::English];

fn toggle_on(s: &AppSettings, hit: ControlHit) -> bool {
    match hit {
        ControlHit::ToggleOpenEditor => s.open_editor_after_capture,
        ControlHit::ToggleAutoCopy => s.auto_copy_clipboard,
        ControlHit::ToggleInstantRelease => s.instant_copy_on_release,
        ControlHit::ToggleAutoSave => s.auto_save,
        ControlHit::TogglePreviewToast => s.show_preview_toast,
        ControlHit::ToggleRecordAudio => s.recording.record_audio,
        ControlHit::ToggleShowCursor => s.recording.show_cursor,
        ControlHit::ToggleCopyVideoFile => s.recording.auto_copy_file_to_clipboard,
        ControlHit::ToggleBeautifier => s.beautifier.enabled,
        ControlHit::ToggleLaunchAtLogin => s.launch_at_login,
        ControlHit::ToggleCheckUpdates => s.check_updates,
        _ => false,
    }
}

/// Split the right end of a row into `n` equal segments.
fn segments(row: D2D_RECT_F, n: usize, seg_w: f32) -> impl Iterator<Item = D2D_RECT_F> {
    let left = row.right - 16.0 - seg_w * n as f32;
    let mid = (row.top + row.bottom) * 0.5;
    (0..n).map(move |i| {
        let l = left + i as f32 * seg_w;
        rect(l, mid - 16.0, l + seg_w, mid + 16.0)
    })
}

fn columns(left: f32, right: f32, top: f32, h: f32, n: usize, gap: f32) -> Vec<D2D_RECT_F> {
    let col_w = (right - left - gap * (n - 1) as f32) / n as f32;
    (0..n)
        .map(|i| {
            let l = left + i as f32 * (col_w + gap);
            rect(l, top, l + col_w, top + h)
        })
        .collect()
}

fn content_x(cw: f32) -> (f32, f32) {
    (SIDEBAR_W + 32.0, cw - 32.0)
}

fn row(cw: f32, top: f32, h: f32, i: usize) -> D2D_RECT_F {
    let (l, r) = content_x(cw);
    rect(l, top + i as f32 * h, r, top + (i + 1) as f32 * h)
}

fn format_row(cw: f32) -> D2D_RECT_F {
    row(cw, BODY_TOP + 5.0 * ROW_H + 14.0, ROW_H, 0)
}

fn padding_row(cw: f32) -> D2D_RECT_F {
    row(cw, 412.0, ROW_H, 0)
}

/// All interactive regions of the current page in keyboard-focus order.
pub(crate) fn layout(page: Page, cw: f32, ch: f32) -> Vec<(D2D_RECT_F, ControlHit)> {
    let mut out = Vec::with_capacity(24);
    for (i, p) in Page::ALL.into_iter().enumerate() {
        let top = 88.0 + i as f32 * 42.0;
        out.push((
            rect(12.0, top, SIDEBAR_W - 12.0, top + 38.0),
            ControlHit::Nav(p),
        ));
    }
    let (l, r) = content_x(cw);
    match page {
        Page::Capture => {
            for (i, hit) in CAPTURE_TOGGLES.into_iter().enumerate() {
                out.push((row(cw, BODY_TOP, ROW_H, i), hit));
            }
            for (seg, (fmt, _)) in segments(format_row(cw), 3, 72.0).zip(FORMATS) {
                out.push((seg, ControlHit::Format(fmt)));
            }
        }
        Page::Showcase => {
            out.push((rect(r - 160.0, 30.0, r, 66.0), ControlHit::ToggleBeautifier));
            for (i, c) in columns(l, r, 336.0, 38.0, 6, 14.0).into_iter().enumerate() {
                out.push((c, ControlHit::BgPreset(i)));
            }
            for (seg, pad) in segments(padding_row(cw), 3, 72.0).zip(PADS) {
                out.push((seg, ControlHit::BgPad(pad)));
            }
        }
        Page::Video => {
            for (c, preset) in columns(l, r, BODY_TOP, 138.0, 3, 14.0)
                .into_iter()
                .zip(VideoPreset::ALL)
            {
                out.push((c, ControlHit::Video(preset)));
            }
            for (i, hit) in VIDEO_TOGGLES.into_iter().enumerate() {
                out.push((row(cw, VIDEO_TOGGLES_TOP, ROW_H, i), hit));
            }
        }
        Page::Hotkeys => {
            for (i, action) in EDITABLE_HOTKEYS.into_iter().enumerate() {
                let rr = row(cw, HOTKEY_TOP, HOTKEY_ROW_H, i);
                out.push((
                    rect(
                        rr.left + 200.0,
                        rr.top + 6.0,
                        rr.right - 92.0,
                        rr.bottom - 6.0,
                    ),
                    ControlHit::EditHotkey(i),
                ));
                out.push((
                    rect(
                        rr.right - 80.0,
                        rr.top + 9.0,
                        rr.right - 14.0,
                        rr.bottom - 9.0,
                    ),
                    ControlHit::Run(action),
                ));
            }
        }
        Page::System => {
            let at = |i| row(cw, BODY_TOP, SYSTEM_ROW_H, i);
            out.push((at(0), ControlHit::ToggleLaunchAtLogin));
            out.push((at(1), ControlHit::ToggleCheckUpdates));
            for (seg, theme) in segments(at(2), 2, 72.0).zip(THEMES) {
                out.push((seg, ControlHit::Theme(theme)));
            }
            for (seg, language) in segments(at(3), 2, 88.0).zip(LANGUAGES) {
                out.push((seg, ControlHit::Language(language)));
            }
            out.extend(segments(at(4), 1, 96.0).map(|s| (s, ControlHit::OpenSaveFolder)));
            out.extend(
                segments(at(5), 2, 88.0)
                    .zip([ControlHit::RegisterAlias, ControlHit::UnregisterAlias]),
            );
        }
    }
    out.push((
        rect(12.0, ch - 56.0, SIDEBAR_W - 12.0, ch - 14.0),
        ControlHit::CaptureNow,
    ));
    out
}

// --- Animation ----------------------------------------------------------------------------------

/// Displayed values easing toward the real settings.
#[derive(Clone, PartialEq)]
pub(crate) struct Anim {
    nav: f32,
    page_in: f32,
    toggles: [f32; TOGGLES.len()],
    pad: [f32; 2],
    /// Opacity of each backdrop, so a change cross-fades.
    presets: [f32; BackgroundPreset::ALL.len()],
    status: f32,
}

impl Anim {
    fn target(s: &AppSettings, page: Page, status_visible: bool) -> Self {
        let (px, py) = if s.beautifier.enabled {
            s.beautifier.resolved_padding(SAMPLE.0, SAMPLE.1)
        } else {
            (0, 0)
        };
        Self {
            nav: page as usize as f32,
            page_in: 1.0,
            toggles: TOGGLES.map(|t| f32::from(u8::from(toggle_on(s, t)))),
            pad: [px as f32 / 100.0, py as f32 / 100.0],
            presets: BackgroundPreset::ALL.map(|p| f32::from(u8::from(p == s.beautifier.preset))),
            status: f32::from(u8::from(status_visible)),
        }
    }

    pub(crate) fn settled(s: &AppSettings, page: Page) -> Self {
        Self::target(s, page, false)
    }

    pub(crate) fn enter_page(&mut self) {
        self.page_in = 0.0;
    }

    /// Advance one frame; returns whether anything is still moving.
    pub(crate) fn step(
        &mut self,
        s: &AppSettings,
        page: Page,
        status_visible: bool,
        reduced_motion: bool,
    ) -> bool {
        let to = Self::target(s, page, status_visible);
        if reduced_motion {
            *self = to;
            return false;
        }
        let ease = |cur: &mut f32, to: f32| {
            let d = to - *cur;
            *cur = if d.abs() < 0.004 { to } else { *cur + d * 0.26 };
        };
        ease(&mut self.nav, to.nav);
        ease(&mut self.page_in, to.page_in);
        ease(&mut self.status, to.status);
        for (c, t) in self.toggles.iter_mut().zip(to.toggles) {
            ease(c, t);
        }
        for (c, t) in self.pad.iter_mut().zip(to.pad) {
            ease(c, t);
        }
        for (c, t) in self.presets.iter_mut().zip(to.presets) {
            ease(c, t);
        }
        *self != to
    }
}

// --- Device resources ---------------------------------------------------------------------------

pub(crate) struct SettingsGfx {
    pub(crate) rt: ID2D1HwndRenderTarget,
    dwrite: IDWriteFactory,
    title: IDWriteTextFormat,
    body: IDWriteTextFormat,
    sub: IDWriteTextFormat,
    wrap: IDWriteTextFormat,
    button: IDWriteTextFormat,
    small: IDWriteTextFormat,
    icon: IDWriteTextFormat,
    icon_large: IDWriteTextFormat,
}

pub(crate) fn create_gfx(hwnd: HWND, w: u32, h: u32, dpi: f32) -> AppResult<SettingsGfx> {
    let err =
        |what: &str, e: windows::core::Error| ApplicationError::Overlay(format!("{what}: {e}"));
    let factory: ID2D1Factory =
        unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
            .map_err(|e| err("D2D1CreateFactory", e))?;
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
    .map_err(|e| err("CreateHwndRenderTarget", e))?;
    let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
        .map_err(|e| err("DWriteCreateFactory", e))?;

    // Windows 11 faces first, Windows 10 equivalents as fallback (icon codepoints are shared).
    let text_face = pick_font(&dwrite, w!("Segoe UI Variable Text"), w!("Segoe UI"));
    let title_face = pick_font(&dwrite, w!("Segoe UI Variable Display"), w!("Segoe UI"));
    let icon_face = pick_font(&dwrite, w!("Segoe Fluent Icons"), w!("Segoe MDL2 Assets"));
    let (normal, semi) = (DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD);
    let font = |face, size, weight, centered| {
        make_font(&dwrite, face, size, weight, centered).map_err(|e| err("CreateTextFormat", e))
    };
    let wrap = unsafe {
        dwrite.CreateTextFormat(
            text_face,
            None,
            normal,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            12.0,
            w!("vi-vn"),
        )
    }
    .map_err(|e| err("CreateTextFormat", e))?;

    Ok(SettingsGfx {
        title: font(title_face, 24.0, semi, false)?,
        body: font(text_face, 13.5, semi, false)?,
        sub: font(text_face, 12.0, normal, false)?,
        button: font(text_face, 12.5, semi, true)?,
        small: font(text_face, 11.5, normal, true)?,
        icon: font(icon_face, 16.0, normal, true)?,
        icon_large: font(icon_face, 24.0, normal, true)?,
        wrap,
        rt,
        dwrite,
    })
}

pub(crate) fn pick_font(dwrite: &IDWriteFactory, preferred: PCWSTR, fallback: PCWSTR) -> PCWSTR {
    let mut fonts = None;
    let (mut index, mut exists) = (0u32, BOOL(0));
    // SAFETY: Out-pointers are valid locals; both names are static NUL-terminated strings.
    unsafe {
        if dwrite.GetSystemFontCollection(&mut fonts, false).is_ok() {
            if let Some(fonts) = &fonts {
                let _ = fonts.FindFamilyName(preferred, &mut index, &mut exists);
            }
        }
    }
    if exists.as_bool() {
        preferred
    } else {
        fallback
    }
}

pub(crate) fn make_font(
    dwrite: &IDWriteFactory,
    face: PCWSTR,
    size: f32,
    weight: DWRITE_FONT_WEIGHT,
    centered: bool,
) -> windows::core::Result<IDWriteTextFormat> {
    unsafe {
        let fmt = dwrite.CreateTextFormat(
            face,
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("vi-vn"),
        )?;
        fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        if centered {
            fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        } else {
            let sign = dwrite.CreateEllipsisTrimmingSign(&fmt)?;
            fmt.SetTrimming(
                &DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                },
                &sign,
            )?;
        }
        Ok(fmt)
    }
}

// --- Painting -----------------------------------------------------------------------------------

/// Title-bar color (`0xRRGGBB`), matching the sidebar so window chrome and app read as one piece.
pub(crate) fn chrome_rgb(theme: AppTheme) -> u32 {
    if theme == AppTheme::Dark {
        0x0C1322
    } else {
        0xE6EFFA
    }
}

struct Palette {
    chrome: ID2D1SolidColorBrush,
    canvas: ID2D1SolidColorBrush,
    card: ID2D1SolidColorBrush,
    line: ID2D1SolidColorBrush,
    fg: ID2D1SolidColorBrush,
    muted: ID2D1SolidColorBrush,
    accent: ID2D1SolidColorBrush,
    solid: ID2D1SolidColorBrush,
    white: ID2D1SolidColorBrush,
    hover: ID2D1SolidColorBrush,
    selected: ID2D1SolidColorBrush,
    track: ID2D1SolidColorBrush,
    danger: ID2D1SolidColorBrush,
}

type Drawn<T> = windows::core::Result<T>;

struct Cx<'a> {
    g: &'a SettingsGfx,
    p: Palette,
    state: &'a SettingsState,
    regions: Vec<(D2D_RECT_F, ControlHit)>,
}

pub(crate) fn solid(rt: &ID2D1HwndRenderTarget, rgb: u32, a: f32) -> Drawn<ID2D1SolidColorBrush> {
    unsafe { rt.CreateSolidColorBrush(&color(rgb, a), None) }
}

pub(crate) fn color(rgb: u32, a: f32) -> D2D1_COLOR_F {
    let ch = |shift: u32| ((rgb >> shift) & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F {
        r: ch(16),
        g: ch(8),
        b: ch(0),
        a,
    }
}

pub(crate) fn paint(state: &SettingsState) -> Drawn<()> {
    let rt = &state.gfx.rt;
    let dark = state.settings.theme == AppTheme::Dark;
    let c = |light: u32, dk: u32| solid(rt, if dark { dk } else { light }, 1.0);
    let ink = if dark { 0xFFFFFF } else { 0x10233F };
    let p = Palette {
        chrome: solid(rt, chrome_rgb(state.settings.theme), 1.0)?,
        canvas: c(0xF8FBFF, 0x131C2E)?,
        card: c(0xFFFFFF, 0x1B273C)?,
        line: c(0xDDE7F3, 0x2A3953)?,
        fg: c(0x0F1C30, 0xEEF4FC)?,
        muted: c(0x54657D, 0x9FB0C9)?,
        accent: c(0x0B6FD6, 0x5CB8FF)?,
        solid: c(0x0B78E3, 0x1C7FE6)?,
        white: solid(rt, 0xFFFFFF, 1.0)?,
        hover: solid(rt, ink, 0.05)?,
        selected: solid(rt, if dark { 0x5CB8FF } else { 0x0B78E3 }, 0.13)?,
        track: c(0xBAC8DA, 0x43546F)?,
        danger: c(0xC81E46, 0xFF7C98)?,
    };
    let cx = Cx {
        g: &state.gfx,
        p,
        state,
        regions: layout(state.page, state.client_w, state.client_h),
    };
    unsafe {
        rt.BeginDraw();
        let drawn = cx.window();
        rt.SetTransform(&translation(0.0));
        rt.EndDraw(None, None)?;
        drawn
    }
}

impl Cx<'_> {
    fn rect_of(&self, hit: ControlHit) -> D2D_RECT_F {
        self.regions
            .iter()
            .find(|(_, h)| *h == hit)
            .map_or(rect(0.0, 0.0, 0.0, 0.0), |(r, _)| *r)
    }

    fn hovered(&self, hit: ControlHit) -> bool {
        self.state.hover == Some(hit)
    }

    fn fill(&self, r: D2D_RECT_F, radius: f32, b: &ID2D1Brush) {
        let rr = D2D1_ROUNDED_RECT {
            rect: r,
            radiusX: radius,
            radiusY: radius,
        };
        unsafe { self.g.rt.FillRoundedRectangle(&rr, b) };
    }

    fn stroke(&self, r: D2D_RECT_F, radius: f32, b: &ID2D1Brush, w: f32) {
        let rr = D2D1_ROUNDED_RECT {
            rect: r,
            radiusX: radius,
            radiusY: radius,
        };
        unsafe { self.g.rt.DrawRoundedRectangle(&rr, b, w, None) };
    }

    fn line(&self, x0: f32, y0: f32, x1: f32, y1: f32, b: &ID2D1Brush, w: f32) {
        unsafe {
            self.g.rt.DrawLine(
                D2D_POINT_2F { x: x0, y: y0 },
                D2D_POINT_2F { x: x1, y: y1 },
                b,
                w,
                None,
            );
        }
    }

    fn dot(&self, x: f32, y: f32, radius: f32, b: &ID2D1Brush) {
        let e = D2D1_ELLIPSE {
            point: D2D_POINT_2F { x, y },
            radiusX: radius,
            radiusY: radius,
        };
        unsafe { self.g.rt.FillEllipse(&e, b) };
    }

    fn text(&self, font: &IDWriteTextFormat, b: &ID2D1Brush, text: &str, r: D2D_RECT_F) {
        let wide = HSTRING::from(text);
        unsafe {
            self.g.rt.DrawText(
                wide.as_wide(),
                font,
                &r,
                b,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    fn text_width(&self, font: &IDWriteTextFormat, text: &str) -> f32 {
        let wide = HSTRING::from(text);
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe {
            if let Ok(l) = self
                .g
                .dwrite
                .CreateTextLayout(wide.as_wide(), font, 2000.0, 40.0)
            {
                let _ = l.GetMetrics(&mut m);
            }
        }
        m.width
    }

    fn gradient(
        &self,
        r: D2D_RECT_F,
        from: D2D1_COLOR_F,
        to: D2D1_COLOR_F,
    ) -> Drawn<ID2D1LinearGradientBrush> {
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: from,
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: to,
            },
        ];
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: D2D_POINT_2F {
                x: r.left,
                y: r.top,
            },
            endPoint: D2D_POINT_2F {
                x: r.right,
                y: r.bottom,
            },
        };
        unsafe {
            let col = self.g.rt.CreateGradientStopCollection(
                &stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            self.g.rt.CreateLinearGradientBrush(&props, None, &col)
        }
    }

    /// Viewfinder corners from the app icon.
    fn corners(&self, r: D2D_RECT_F, len: f32, b: &ID2D1Brush, w: f32) {
        let h = w * 0.5;
        for (x, dx) in [(r.left, 1.0), (r.right, -1.0)] {
            for (y, dy) in [(r.top, 1.0), (r.bottom, -1.0)] {
                self.line(x - dx * h, y, x + dx * len, y, b, w);
                self.line(x, y, x, y + dy * len, b, w);
            }
        }
    }

    // --- Shared pieces ---

    fn window(&self) -> Drawn<()> {
        let (cw, ch) = (self.state.client_w, self.state.client_h);
        let p = &self.p;
        self.fill(rect(0.0, 0.0, cw, ch), 0.0, &p.chrome);
        // Content sheet: only its top-left corner is visible as rounded.
        self.fill(rect(SIDEBAR_W, 0.0, cw + 20.0, ch + 20.0), 12.0, &p.canvas);
        self.sidebar(ch)?;

        let dy = (1.0 - self.state.anim.page_in) * 14.0;
        unsafe { self.g.rt.SetTransform(&translation(dy)) };
        match self.state.page {
            Page::Capture => self.page_capture(),
            Page::Showcase => self.page_showcase()?,
            Page::Video => self.page_video(),
            Page::Hotkeys => self.page_hotkeys()?,
            Page::System => self.page_system(),
        }
        unsafe { self.g.rt.SetTransform(&translation(0.0)) };

        if let Some(hit) = self.state.focus {
            let r = self.rect_of(hit);
            if r.right > r.left {
                self.stroke(inset(r, 1.0), 8.0, &p.fg, 2.0);
            }
        }
        self.status_pill();
        Ok(())
    }

    fn sidebar(&self, ch: f32) -> Drawn<()> {
        let p = &self.p;
        let logo = rect(20.0, 22.0, 60.0, 62.0);
        let grad = self.gradient(logo, color(0x45D3FF, 1.0), color(0x4A45E4, 1.0))?;
        self.fill(logo, 11.0, &grad);
        self.corners(inset(logo, 10.0), 6.0, &p.white, 2.4);
        self.dot(40.0, 42.0, 5.4, &p.white);
        self.dot(40.0, 42.0, 2.6, &p.solid);
        self.text(
            &self.g.body,
            &p.fg,
            "SkyfSnap",
            rect(72.0, 22.0, SIDEBAR_W, 43.0),
        );
        let version = tf!("Phiên bản {}", "Version {}", skyfsnap_domain::APP_VERSION);
        self.text(
            &self.g.sub,
            &p.muted,
            &version,
            rect(72.0, 41.0, SIDEBAR_W, 60.0),
        );

        let y = 88.0 + self.state.anim.nav * 42.0;
        self.fill(rect(12.0, y, SIDEBAR_W - 12.0, y + 38.0), 8.0, &p.selected);
        for page in Page::ALL {
            let hit = ControlHit::Nav(page);
            let r = self.rect_of(hit);
            let active = page == self.state.page;
            if self.hovered(hit) && !active {
                self.fill(r, 8.0, &p.hover);
            }
            let (glyph, label) = match page {
                Page::Capture => ("\u{E722}", tr("Chụp ảnh", "Capture")),
                Page::Showcase => ("\u{E790}", tr("Khung nền", "Backdrop")),
                Page::Video => ("\u{E714}", tr("Quay video", "Record video")),
                Page::Hotkeys => ("\u{E765}", tr("Phím tắt", "Shortcuts")),
                Page::System => ("\u{E713}", tr("Hệ thống", "System")),
            };
            let tint = if active { &p.accent } else { &p.muted };
            self.text(
                &self.g.icon,
                tint,
                glyph,
                rect(r.left + 8.0, r.top, r.left + 36.0, r.bottom),
            );
            let label_brush = if active { &p.accent } else { &p.fg };
            self.text(
                &self.g.body,
                label_brush,
                label,
                rect(r.left + 46.0, r.top, r.right, r.bottom),
            );
        }

        let b = rect(12.0, ch - 56.0, SIDEBAR_W - 12.0, ch - 14.0);
        let grad = self.gradient(b, color(0x0A84E0, 1.0), color(0x4A45E4, 1.0))?;
        self.fill(b, 10.0, &grad);
        if self.hovered(ControlHit::CaptureNow) {
            let glow = solid(&self.g.rt, 0xFFFFFF, 0.14)?;
            self.fill(b, 10.0, &glow);
        }
        self.text(
            &self.g.icon,
            &p.white,
            "\u{E722}",
            rect(b.left + 30.0, b.top, b.left + 54.0, b.bottom),
        );
        self.text(
            &self.g.button,
            &p.white,
            tr("Chụp ngay", "Capture now"),
            rect(b.left + 50.0, b.top, b.right - 20.0, b.bottom),
        );
        Ok(())
    }

    fn heading(&self, title: &str, sub: &str) {
        let (l, r) = content_x(self.state.client_w);
        self.text(&self.g.title, &self.p.fg, title, rect(l, 22.0, r, 54.0));
        self.text(&self.g.sub, &self.p.muted, sub, rect(l, 54.0, r, 76.0));
    }

    /// Card holding `n` rows separated by hairlines.
    fn card(&self, top: f32, h: f32, n: usize) {
        let first = row(self.state.client_w, top, h, 0);
        let r = rect(first.left, top, first.right, top + h * n as f32);
        self.fill(r, 10.0, &self.p.card);
        self.stroke(r, 10.0, &self.p.line, 1.0);
        for i in 1..n {
            let y = top + h * i as f32;
            self.line(r.left + 54.0, y, r.right, y, &self.p.line, 1.0);
        }
    }

    fn row_text(&self, r: D2D_RECT_F, glyph: &str, title: &str, sub: &str, right_pad: f32) {
        let mid = (r.top + r.bottom) * 0.5;
        self.text(
            &self.g.icon,
            &self.p.accent,
            glyph,
            rect(r.left + 14.0, r.top, r.left + 42.0, r.bottom),
        );
        let x = r.left + 54.0;
        let right = r.right - right_pad;
        self.text(
            &self.g.body,
            &self.p.fg,
            title,
            rect(x, mid - 20.0, right, mid),
        );
        self.text(
            &self.g.sub,
            &self.p.muted,
            sub,
            rect(x, mid - 1.0, right, mid + 19.0),
        );
    }

    fn switch(&self, hit: ControlHit, right: f32, mid: f32) {
        let t = TOGGLES
            .iter()
            .position(|h| *h == hit)
            .map_or(0.0, |i| self.state.anim.toggles[i]);
        let r = rect(right - 42.0, mid - 11.0, right, mid + 11.0);
        self.fill(r, 11.0, &self.p.track);
        if let Ok(on) = solid(
            &self.g.rt,
            if self.state.settings.theme == AppTheme::Dark {
                0x1C7FE6
            } else {
                0x0B78E3
            },
            t,
        ) {
            self.fill(r, 11.0, &on);
        }
        let grow = if self.hovered(hit) { 1.0 } else { 0.0 };
        self.dot(r.left + 11.0 + t * 20.0, mid, 7.5 + grow, &self.p.white);
    }

    fn toggle_row(&self, hit: ControlHit, glyph: &str, title: &str, sub: &str) {
        let r = self.rect_of(hit);
        if self.hovered(hit) {
            self.fill(inset(r, 3.0), 8.0, &self.p.hover);
        }
        self.row_text(r, glyph, title, sub, 74.0);
        self.switch(hit, r.right - 16.0, (r.top + r.bottom) * 0.5);
    }

    fn segmented(&self, items: &[(ControlHit, &str, bool)]) {
        let (Some(first), Some(last)) = (items.first(), items.last()) else {
            return;
        };
        let (a, z) = (self.rect_of(first.0), self.rect_of(last.0));
        self.fill(rect(a.left, a.top, z.right, z.bottom), 8.0, &self.p.canvas);
        self.stroke(
            rect(a.left, a.top, z.right, z.bottom),
            8.0,
            &self.p.line,
            1.0,
        );
        for (hit, label, active) in items {
            let r = self.rect_of(*hit);
            if *active {
                self.fill(inset(r, 3.0), 6.0, &self.p.solid);
            } else if self.hovered(*hit) {
                self.fill(inset(r, 3.0), 6.0, &self.p.hover);
            }
            let b = if *active { &self.p.white } else { &self.p.fg };
            self.text(&self.g.button, b, label, r);
        }
    }

    fn button(&self, hit: ControlHit, label: &str) {
        let r = self.rect_of(hit);
        let r = rect(r.left + 3.0, r.top, r.right, r.bottom);
        self.fill(r, 7.0, &self.p.canvas);
        if self.hovered(hit) {
            self.fill(r, 7.0, &self.p.selected);
        }
        self.stroke(r, 7.0, &self.p.line, 1.0);
        self.text(&self.g.button, &self.p.fg, label, r);
    }

    /// Draw one physical-looking key and return its right edge.
    fn keycap(&self, x: f32, mid: f32, label: &str) -> f32 {
        let w = (self.text_width(&self.g.button, label) + 18.0).max(28.0);
        let r = rect(x, mid - 14.0, x + w, mid + 12.0);
        self.fill(
            rect(r.left, r.top + 2.0, r.right, r.bottom + 3.0),
            6.0,
            &self.p.track,
        );
        self.fill(r, 6.0, &self.p.canvas);
        self.stroke(r, 6.0, &self.p.track, 1.0);
        self.text(&self.g.button, &self.p.fg, label, r);
        r.right
    }

    fn status_pill(&self) {
        let t = self.state.anim.status;
        if t < 0.02 || self.state.status.is_empty() {
            return;
        }
        let (l, r) = content_x(self.state.client_w);
        let w = (self.text_width(&self.g.sub, &self.state.status) + 58.0).min(r - l);
        let x = (l + r - w) * 0.5;
        let y = self.state.client_h - 50.0 + (1.0 - t) * 54.0;
        let pill = rect(x, y, x + w, y + 34.0);
        self.fill(pill, 17.0, &self.p.fg);
        let (glyph, dot) = if self.state.status_is_error {
            ("\u{E7BA}", &self.p.danger)
        } else {
            ("\u{E73E}", &self.p.accent)
        };
        // Tint sits on its own disc so it stays legible on the inverted pill.
        self.dot(x + 19.0, y + 17.0, 11.0, &self.p.card);
        self.text(
            &self.g.icon,
            dot,
            glyph,
            rect(x + 8.0, y + 6.0, x + 30.0, y + 28.0),
        );
        self.text(
            &self.g.sub,
            &self.p.canvas,
            &self.state.status,
            rect(x + 38.0, y, x + w - 14.0, y + 34.0),
        );
    }

    // --- Pages ---

    fn page_capture(&self) {
        self.heading(
            tr("Chụp ảnh", "Capture"),
            tr(
                "Điều gì xảy ra ngay sau khi bạn chọn xong một vùng.",
                "What happens right after you select a region.",
            ),
        );
        self.card(BODY_TOP, ROW_H, CAPTURE_TOGGLES.len());
        let rows = [
            (
                "\u{E70F}",
                tr("Mở trình chỉnh sửa", "Open the editor"),
                tr(
                    "Vẽ, gõ chữ, làm mờ, đánh số trước khi gửi",
                    "Draw, type, blur and number before sending",
                ),
            ),
            (
                "\u{E8C8}",
                tr(
                    "Tự sao chép vào clipboard",
                    "Copy to clipboard automatically",
                ),
                tr(
                    "Bấm Ctrl+V để dán thẳng vào Zalo, Discord, Slack",
                    "Press Ctrl+V to paste into Zalo, Discord or Slack",
                ),
            ),
            (
                "\u{E7A8}",
                tr("Thả chuột là chụp luôn", "Capture on mouse release"),
                tr(
                    "Giữ Shift khi thả nếu muốn căn chỉnh thêm",
                    "Hold Shift while releasing to adjust first",
                ),
            ),
            (
                "\u{E74E}",
                tr("Tự lưu thành file", "Save to a file automatically"),
                tr(
                    "Lưu vào thư mục ảnh, không cần bấm Lưu",
                    "Goes to your pictures folder, no need to press Save",
                ),
            ),
            (
                "\u{E8A7}",
                tr(
                    "Hiện ảnh thu nhỏ ở góc màn hình",
                    "Show a thumbnail in the screen corner",
                ),
                tr(
                    "Chỉ hiện khi đã tắt trình chỉnh sửa",
                    "Only when the editor is turned off",
                ),
            ),
        ];
        for (hit, (glyph, title, sub)) in CAPTURE_TOGGLES.into_iter().zip(rows) {
            self.toggle_row(hit, glyph, title, sub);
        }
        let fr = format_row(self.state.client_w);
        self.card(fr.top, ROW_H, 1);
        self.row_text(
            fr,
            "\u{E91B}",
            tr("Định dạng ảnh", "Image format"),
            match self.state.settings.default_format {
                ImageFormat::Png => tr(
                    "Nét tuyệt đối, giữ được nền trong suốt",
                    "Perfectly sharp, keeps transparency",
                ),
                ImageFormat::Webp => tr(
                    "Nhẹ hơn PNG, hợp để đưa lên web",
                    "Smaller than PNG, good for the web",
                ),
                ImageFormat::Jpeg => tr(
                    "Mở được ở mọi nơi, không có nền trong suốt",
                    "Opens anywhere, no transparency",
                ),
            },
            240.0,
        );
        self.segmented(&FORMATS.map(|(f, label)| {
            (
                ControlHit::Format(f),
                label,
                self.state.settings.default_format == f,
            )
        }));
    }

    fn page_showcase(&self) -> Drawn<()> {
        self.heading(
            tr("Khung nền", "Backdrop"),
            tr(
                "Bọc ảnh chụp trong nền màu, bo góc và đổ bóng.",
                "Wrap screenshots in color, with rounded corners and a shadow.",
            ),
        );
        let p = &self.p;
        let cfg = self.state.settings.beautifier;
        let t = self.rect_of(ControlHit::ToggleBeautifier);
        let mid = (t.top + t.bottom) * 0.5;
        let label = if cfg.enabled {
            tr("Đang bật", "On")
        } else {
            tr("Đang tắt", "Off")
        };
        let label_left = t.right - 53.0 - self.text_width(&self.g.body, label);
        self.text(
            &self.g.body,
            &p.fg,
            label,
            rect(label_left, t.top, t.right - 50.0, t.bottom),
        );
        self.switch(ControlHit::ToggleBeautifier, t.right, mid);

        self.preview()?;

        let swatch_active = |preset| cfg.enabled && cfg.preset == preset;
        for (i, preset) in BackgroundPreset::ALL.into_iter().enumerate() {
            let hit = ControlHit::BgPreset(i);
            let r = self.rect_of(hit);
            let fill = backdrop_brush(&self.g.rt, preset, &r, 6.0, 1.0)?;
            self.fill(r, 6.0, &fill);
            self.stroke(r, 6.0, &p.line, 1.0);
            let active = swatch_active(preset);
            if active {
                self.corners(inset(r, -4.5), 9.0, &p.accent, 2.4);
            } else if self.hovered(hit) {
                self.corners(inset(r, -4.5), 6.0, &p.track, 2.0);
            }
            self.text(
                &self.g.small,
                if active { &p.accent } else { &p.muted },
                preset.display_name(),
                rect(r.left - 6.0, r.bottom + 6.0, r.right + 6.0, r.bottom + 26.0),
            );
        }

        let pr = padding_row(self.state.client_w);
        self.card(pr.top, ROW_H, 1);
        self.row_text(
            pr,
            "\u{E740}",
            tr("Độ rộng viền", "Padding"),
            tr("Khoảng nền chừa quanh ảnh", "Space left around the image"),
            240.0,
        );
        self.segmented(&PADS.map(|pad| {
            let label = match pad {
                28 => tr("Gọn", "Slim"),
                48 => tr("Vừa", "Medium"),
                _ => tr("Rộng", "Wide"),
            };
            (ControlHit::BgPad(pad), label, cfg.padding == pad)
        }));
        Ok(())
    }

    /// Sample screenshot rendered with the same padding and corner rules as the real export.
    fn preview(&self) -> Drawn<()> {
        let p = &self.p;
        let a = &self.state.anim;
        let cfg = self.state.settings.beautifier;
        let (l, r) = content_x(self.state.client_w);
        let stage = rect(l, BODY_TOP, r, 322.0);
        self.fill(stage, 10.0, &p.chrome);
        unsafe {
            self.g
                .rt
                .PushAxisAlignedClip(&stage, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE)
        };

        let (sw, sh) = (SAMPLE.0 as f32, SAMPLE.1 as f32);
        // Fixed scale (widest frame fits), so changing the padding visibly changes the frame.
        let s = (stage.bottom - stage.top - 20.0) / (sh + 2.0 * 72.0);
        let (cx, cy) = (
            (stage.left + stage.right) * 0.5,
            (stage.top + stage.bottom) * 0.5,
        );
        let around = |w: f32, h: f32| {
            rect(
                cx - w * 0.5 * s,
                cy - h * 0.5 * s,
                cx + w * 0.5 * s,
                cy + h * 0.5 * s,
            )
        };
        let shown = a.toggles[8];
        let frame = around(sw + a.pad[0] * 200.0, sh + a.pad[1] * 200.0);
        let shot = around(sw, sh);
        let radius = cfg.resolved_radius(SAMPLE.0, SAMPLE.1) * s;
        if shown > 0.01 {
            let outer = cfg.resolved_outer_radius(SAMPLE.0, SAMPLE.1) * s;
            for (preset, weight) in BackgroundPreset::ALL.into_iter().zip(a.presets) {
                if weight > 0.01 {
                    let fill = backdrop_brush(&self.g.rt, preset, &frame, 8.0, weight * shown)?;
                    self.fill(frame, outer, &fill);
                }
            }
            let layers = cfg.shadow_layers((a.pad[1] * 100.0) as u32);
            paint_shadow(&self.g.rt, &shot, radius, &layers, s, shown)?;
        }
        self.sample_shot(shot, radius)?;
        unsafe { self.g.rt.PopAxisAlignedClip() };
        Ok(())
    }

    /// A small annotated report, showing the kind of image people actually send.
    fn sample_shot(&self, r: D2D_RECT_F, radius: f32) -> Drawn<()> {
        let rt = &self.g.rt;
        let paper = solid(rt, 0xFFFFFF, 1.0)?;
        let ink = solid(rt, 0x1B2A41, 1.0)?;
        let soft = solid(rt, 0xE3EAF4, 1.0)?;
        let bar = solid(rt, 0x9CC9F5, 1.0)?;
        let peak = solid(rt, 0x0B78E3, 1.0)?;
        let red = solid(rt, 0xEB2F5B, 1.0)?;
        let marker = solid(rt, 0xFFE36B, 1.0)?;
        self.fill(r, radius, &paper);
        let (x, y) = (r.left + 18.0, r.top + 12.0);
        self.fill(rect(x - 3.0, y + 3.0, x + 92.0, y + 19.0), 2.0, &marker);
        self.text(
            &self.g.body,
            &ink,
            tr("Báo cáo tuần", "Weekly report"),
            rect(x, y, x + 130.0, y + 22.0),
        );
        for (i, w) in [96.0, 78.0, 88.0, 60.0].into_iter().enumerate() {
            let ly = y + 36.0 + i as f32 * 15.0;
            self.fill(rect(x, ly, x + w, ly + 6.0), 3.0, &soft);
        }
        let base = r.bottom - 18.0;
        let bx = r.left + 128.0;
        for (i, h) in [34.0, 52.0, 44.0, 66.0, 96.0].into_iter().enumerate() {
            let l = bx + i as f32 * 26.0;
            let b = if i == 4 { &peak } else { &bar };
            self.fill(rect(l, base - h, l + 17.0, base), 3.0, b);
        }
        let hot = rect(bx + 98.0, base - 103.0, bx + 127.0, base + 5.0);
        self.stroke(hot, 4.0, &red, 2.2);
        self.dot(hot.left, hot.top, 8.0, &red);
        self.text(
            &self.g.small,
            &paper,
            "1",
            rect(hot.left - 8.0, hot.top - 8.5, hot.left + 8.0, hot.top + 7.5),
        );
        Ok(())
    }

    fn page_video(&self) {
        self.heading(
            tr("Quay video", "Record video"),
            tr(
                "Chọn kiểu quay mặc định cho mỗi lần bấm Quay video.",
                "Choose the default used by Record video.",
            ),
        );
        let p = &self.p;
        for preset in VideoPreset::ALL {
            let hit = ControlHit::Video(preset);
            let r = self.rect_of(hit);
            let active = self.state.settings.recording.preset == preset;
            let (glyph, name, desc) = match preset {
                VideoPreset::ChatMp4 => (
                    "\u{E8BD}",
                    tr("Gửi chat", "For chat"),
                    tr(
                        "File nhẹ, chữ trên màn hình vẫn nét",
                        "Small file, on-screen text stays sharp",
                    ),
                ),
                VideoPreset::Smooth60Mp4 => (
                    "\u{E714}",
                    tr("Mượt 60fps", "Smooth 60fps"),
                    tr(
                        "Cho demo và chuyển động nhanh, file lớn hơn",
                        "For demos and fast motion, larger file",
                    ),
                ),
                VideoPreset::GifCompact => (
                    "\u{E8EE}",
                    tr("Ảnh động GIF", "Animated GIF"),
                    tr(
                        "Tự lặp trong khung chat, không có tiếng",
                        "Loops in chat, no sound",
                    ),
                ),
            };
            self.fill(r, 10.0, &p.card);
            if active {
                self.fill(r, 10.0, &p.selected);
                self.corners(inset(r, 1.0), 16.0, &p.accent, 2.6);
            } else {
                if self.hovered(hit) {
                    self.fill(r, 10.0, &p.hover);
                }
                self.stroke(r, 10.0, &p.line, 1.0);
            }
            self.text(
                &self.g.icon_large,
                if active { &p.accent } else { &p.muted },
                glyph,
                rect(r.left + 14.0, r.top + 14.0, r.left + 44.0, r.top + 44.0),
            );
            let spec = format!(
                "{} · {}fps",
                preset.extension().to_uppercase(),
                preset.target_fps()
            );
            self.text(
                &self.g.small,
                if active { &p.accent } else { &p.muted },
                &spec,
                rect(r.right - 92.0, r.top + 18.0, r.right - 12.0, r.top + 40.0),
            );
            self.text(
                &self.g.body,
                &p.fg,
                name,
                rect(r.left + 16.0, r.top + 56.0, r.right - 10.0, r.top + 78.0),
            );
            self.text(
                &self.g.wrap,
                &p.muted,
                desc,
                rect(r.left + 16.0, r.top + 80.0, r.right - 14.0, r.bottom - 8.0),
            );
        }
        self.card(VIDEO_TOGGLES_TOP, ROW_H, VIDEO_TOGGLES.len());
        let rows = [
            (
                "\u{E767}",
                tr("Ghi âm thanh máy tính", "Record computer audio"),
                tr(
                    "Thu tiếng đang phát ra loa, chỉ áp dụng cho MP4",
                    "Captures what the speakers play, MP4 only",
                ),
            ),
            (
                "\u{E8B0}",
                tr("Hiện con trỏ chuột", "Show the mouse pointer"),
                tr(
                    "Người xem thấy bạn đang chỉ vào đâu",
                    "Viewers see where you are pointing",
                ),
            ),
            (
                "\u{E8C8}",
                tr(
                    "Tự sao chép file video",
                    "Copy the video file automatically",
                ),
                tr(
                    "Dừng quay xong bấm Ctrl+V là gửi được",
                    "Stop recording, then press Ctrl+V to send",
                ),
            ),
        ];
        for (hit, (glyph, title, sub)) in VIDEO_TOGGLES.into_iter().zip(rows) {
            self.toggle_row(hit, glyph, title, sub);
        }
    }

    fn page_hotkeys(&self) -> Drawn<()> {
        self.heading(
            tr("Phím tắt", "Shortcuts"),
            tr(
                "Bấm vào tổ hợp phím để đổi. Có hiệu lực ngay.",
                "Click a shortcut to change it. Takes effect immediately.",
            ),
        );
        let p = &self.p;
        let (l, r) = content_x(self.state.client_w);
        let hero = rect(l, BODY_TOP, r, 164.0);
        let prtsc_on = self
            .state
            .settings
            .hotkeys
            .iter()
            .any(|h| h.key == KeyCode::PrintScreen && h.modifiers.is_empty());
        let grad = self.gradient(hero, color(0x0A84E0, 1.0), color(0x4A45E4, 1.0))?;
        self.fill(hero, 10.0, &grad);
        self.corners(rect(l + 18.0, 108.0, l + 98.0, 148.0), 9.0, &p.white, 2.4);
        self.text(
            &self.g.button,
            &p.white,
            "PrtSc",
            rect(l + 18.0, 108.0, l + 98.0, 148.0),
        );
        self.text(
            &self.g.body,
            &p.white,
            if prtsc_on {
                tr("Chỉ cần nhớ một phím", "Just one key to remember")
            } else {
                tr("Phím PrintScreen đang tắt", "The PrintScreen key is off")
            },
            rect(l + 118.0, 107.0, r - 12.0, 128.0),
        );
        self.text(
            &self.g.sub,
            &p.white,
            if prtsc_on {
                tr(
                    "PrintScreen mở thanh chọn: chụp, quay, cuộn trang, OCR, ghim ảnh.",
                    "PrintScreen opens the mode bar: capture, record, scroll, OCR, pin.",
                )
            } else {
                tr(
                    "Dùng các tổ hợp phím bên dưới để mở từng tính năng.",
                    "Use the shortcuts below to open each feature.",
                )
            },
            rect(l + 118.0, 127.0, r - 12.0, 149.0),
        );

        self.card(HOTKEY_TOP, HOTKEY_ROW_H, EDITABLE_HOTKEYS.len());
        for (i, action) in EDITABLE_HOTKEYS.into_iter().enumerate() {
            let label = hotkey_name(action);
            let rr = row(self.state.client_w, HOTKEY_TOP, HOTKEY_ROW_H, i);
            let mid = (rr.top + rr.bottom) * 0.5;
            let glyph = match action {
                AppAction::CaptureRegion => "\u{E7A8}",
                AppAction::RecordRegion => "\u{E714}",
                AppAction::CaptureScrolling => "\u{EC8F}",
                AppAction::OcrRegion => "\u{E8D2}",
                _ => "\u{E718}",
            };
            self.text(
                &self.g.icon,
                &p.accent,
                glyph,
                rect(rr.left + 14.0, rr.top, rr.left + 42.0, rr.bottom),
            );
            self.text(
                &self.g.body,
                &p.fg,
                label,
                rect(rr.left + 54.0, rr.top, rr.left + 196.0, rr.bottom),
            );
            let edit = ControlHit::EditHotkey(i);
            let er = self.rect_of(edit);
            let x = er.left + 8.0;
            if self.state.editing_hotkey == Some(i) {
                self.fill(er, 8.0, &p.selected);
                self.corners(inset(er, 1.0), 9.0, &p.accent, 2.4);
                self.capture_prompt(x, mid, er.right);
            } else {
                if self.hovered(edit) {
                    self.fill(er, 8.0, &p.hover);
                    self.text(
                        &self.g.small,
                        &p.muted,
                        tr("Đổi", "Edit"),
                        rect(er.right - 44.0, er.top, er.right - 6.0, er.bottom),
                    );
                }
                match editable_binding(&self.state.settings, action) {
                    Some(hk) => {
                        self.chord(x, mid, &hk.format());
                    }
                    None => self.text(
                        &self.g.sub,
                        &p.muted,
                        tr("Chưa gán", "Not set"),
                        rect(x, er.top, er.right, er.bottom),
                    ),
                }
            }
            self.button(ControlHit::Run(action), tr("Mở", "Open"));
        }
        Ok(())
    }

    fn chord(&self, mut x: f32, mid: f32, chord: &str) -> f32 {
        for (i, key) in chord.split('+').enumerate() {
            if i > 0 {
                self.text(
                    &self.g.small,
                    &self.p.muted,
                    "+",
                    rect(x, mid - 14.0, x + 16.0, mid + 12.0),
                );
                x += 16.0;
            }
            x = self.keycap(x, mid, key);
        }
        x
    }

    /// While recording a shortcut, echo the modifiers being held.
    fn capture_prompt(&self, x: f32, mid: f32, right: f32) {
        let down = |vk: VIRTUAL_KEY| unsafe { GetKeyState(i32::from(vk.0)) } < 0;
        let held: Vec<&str> = [(VK_CONTROL, "Ctrl"), (VK_MENU, "Alt"), (VK_SHIFT, "Shift")]
            .into_iter()
            .filter(|(vk, _)| down(*vk))
            .map(|(_, name)| name)
            .collect();
        let (x, hint) = if held.is_empty() {
            (
                x,
                tr(
                    "Bấm tổ hợp phím mới, Esc để hủy",
                    "Press new shortcut, Esc to cancel",
                ),
            )
        } else {
            (
                self.chord(x, mid, &held.join("+")) + 10.0,
                tr("+ một phím nữa", "+ one more key"),
            )
        };
        self.text(
            &self.g.sub,
            &self.p.accent,
            hint,
            rect(x, mid - 14.0, right, mid + 12.0),
        );
    }

    fn page_system(&self) {
        self.heading(
            tr("Hệ thống", "System"),
            tr(
                "Cách SkyfSnap chạy trên máy của bạn.",
                "How SkyfSnap runs on your computer.",
            ),
        );
        self.card(BODY_TOP, SYSTEM_ROW_H, 6);
        let at = |i| row(self.state.client_w, BODY_TOP, SYSTEM_ROW_H, i);
        self.toggle_row(
            ControlHit::ToggleLaunchAtLogin,
            "\u{E7E8}",
            tr("Khởi động cùng Windows", "Start with Windows"),
            tr(
                "Chạy ngầm ở khay hệ thống, PrintScreen luôn sẵn sàng",
                "Runs in the system tray, PrintScreen is always ready",
            ),
        );
        self.toggle_row(
            ControlHit::ToggleCheckUpdates,
            "\u{E895}",
            tr("Báo khi có bản mới", "Tell me about new versions"),
            tr(
                "Mỗi ngày hỏi GitHub một lần, không gửi dữ liệu của bạn",
                "Asks GitHub once a day, sends none of your data",
            ),
        );
        self.row_text(
            at(2),
            "\u{E706}",
            tr("Giao diện", "Theme"),
            tr(
                "Áp dụng cho cửa sổ này và trình chỉnh sửa ảnh",
                "Applies to this window and the image editor",
            ),
            170.0,
        );
        self.segmented(&THEMES.map(|t| {
            let label = match t {
                AppTheme::Light => tr("Sáng", "Light"),
                AppTheme::Dark => tr("Tối", "Dark"),
            };
            (ControlHit::Theme(t), label, self.state.settings.theme == t)
        }));
        // Named in their own language so either reader can find the way back.
        self.row_text(
            at(3),
            "\u{E774}",
            tr("Ngôn ngữ", "Language"),
            tr(
                "Đổi ngay cho toàn bộ ứng dụng",
                "Changes the whole app immediately",
            ),
            200.0,
        );
        self.segmented(&LANGUAGES.map(|l| {
            let name = if l.is_english() {
                "English"
            } else {
                "Tiếng Việt"
            };
            let active = self.state.settings.language.is_english() == l.is_english();
            (ControlHit::Language(l), name, active)
        }));
        self.row_text(
            at(4),
            "\u{E8B7}",
            tr("Thư mục lưu", "Save folder"),
            &self.state.settings.save_dir.display().to_string(),
            126.0,
        );
        self.button(ControlHit::OpenSaveFolder, tr("Mở thư mục", "Open folder"));
        self.row_text(
            at(5),
            "\u{E756}",
            tr("Lệnh ss", "The ss command"),
            tr(
                "Gõ ss trong Win+R hoặc ô tìm kiếm để chụp ngay",
                "Type ss in Win+R or Search to capture",
            ),
            204.0,
        );
        self.button(ControlHit::RegisterAlias, tr("Đăng ký", "Register"));
        self.button(ControlHit::UnregisterAlias, tr("Gỡ", "Remove"));
    }
}

/// The binding shown and edited for `action`; bare PrintScreen is a fixed extra for region capture.
pub(crate) fn editable_binding(s: &AppSettings, action: AppAction) -> Option<HotkeyBinding> {
    s.hotkeys
        .iter()
        .copied()
        .find(|hk| hk.action == action && !is_fixed_print_screen(hk))
}

pub(crate) fn is_fixed_print_screen(hk: &HotkeyBinding) -> bool {
    hk.action == AppAction::CaptureRegion && hk.key == KeyCode::PrintScreen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_stay_inside_the_window_and_never_overlap() {
        let (cw, ch) = (884.0, 561.0);
        for page in Page::ALL {
            let regions = layout(page, cw, ch);
            for (i, (a, hit)) in regions.iter().enumerate() {
                assert!(
                    a.left >= 0.0 && a.top >= 0.0 && a.right <= cw && a.bottom <= ch,
                    "{hit:?} leaves the window"
                );
                for (b, other) in &regions[i + 1..] {
                    let overlap = a.left < b.right
                        && b.left < a.right
                        && a.top < b.bottom
                        && b.top < a.bottom;
                    assert!(!overlap, "{hit:?} overlaps {other:?}");
                    assert_ne!(hit, other);
                }
            }
        }
    }

    #[test]
    fn animation_settles_on_the_current_settings() {
        let mut s = AppSettings::default();
        let mut anim = Anim::settled(&s, Page::Capture);
        s.beautifier.enabled = true;
        s.auto_save = true;
        let frames = (0..200)
            .take_while(|_| anim.step(&s, Page::System, false, false))
            .count();
        assert!(frames > 0 && frames < 100);
        assert!(anim == Anim::settled(&s, Page::System));
    }
}
