//! Direct2D painting of the Showcase backdrop, shared by the preview editor and Settings.
//!
//! Colours and shadow come from the same domain tables as the exported image.

use skyfsnap_domain::backdrop::MESH_SIZE;
use skyfsnap_domain::beautifier::{BackgroundPreset, ShadowLayer, SHADOW_RGB};
use windows::core::Result;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1BitmapBrush, ID2D1RenderTarget, D2D1_BITMAP_BRUSH_PROPERTIES,
    D2D1_BITMAP_INTERPOLATION_MODE, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_BITMAP_PROPERTIES, D2D1_BRUSH_PROPERTIES,
    D2D1_EXTEND_MODE, D2D1_EXTEND_MODE_CLAMP, D2D1_EXTEND_MODE_WRAP, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

/// Bands used to draw one soft shadow; each is far below a visible step.
const SHADOW_BANDS: usize = 22;

fn brush(
    rt: &ID2D1RenderTarget,
    side: u32,
    bgra: &[u8],
    transform: Matrix3x2,
    extend: D2D1_EXTEND_MODE,
    interpolation: D2D1_BITMAP_INTERPOLATION_MODE,
    opacity: f32,
) -> Result<ID2D1BitmapBrush> {
    assert_eq!(bgra.len(), (side * side * 4) as usize);
    let format = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_IGNORE,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };
    let size = D2D_SIZE_U {
        width: side,
        height: side,
    };
    let tiling = D2D1_BITMAP_BRUSH_PROPERTIES {
        extendModeX: extend,
        extendModeY: extend,
        interpolationMode: interpolation,
    };
    let look = D2D1_BRUSH_PROPERTIES { opacity, transform };
    // SAFETY: `bgra` holds `side * side` pixels (checked above) and is copied by the call.
    unsafe {
        let bitmap = rt.CreateBitmap(size, Some(bgra.as_ptr().cast()), side * 4, &format)?;
        rt.CreateBitmapBrush(&bitmap, Some(&tiling), Some(&look))
    }
}

fn place(r: &D2D_RECT_F, scale_x: f32, scale_y: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: scale_x,
        M12: 0.0,
        M21: 0.0,
        M22: scale_y,
        M31: r.left,
        M32: r.top,
    }
}

/// Brush covering `r` with the preset's colours, or a checkerboard for the transparent one.
pub(crate) fn backdrop_brush(
    rt: &ID2D1RenderTarget,
    preset: BackgroundPreset,
    r: &D2D_RECT_F,
    cell: f32,
    opacity: f32,
) -> Result<ID2D1BitmapBrush> {
    if let Some(mesh) = preset.mesh() {
        let side = MESH_SIZE as f32;
        let fit = place(r, (r.right - r.left) / side, (r.bottom - r.top) / side);
        let (extend, mode) = (
            D2D1_EXTEND_MODE_CLAMP,
            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
        );
        brush(
            rt,
            MESH_SIZE as u32,
            &mesh.bgra(),
            fit,
            extend,
            mode,
            opacity,
        )
    } else {
        let (a, b) = ([255, 253, 253, 255], [240, 232, 227, 255]);
        let tile = [a, b, b, a].concat();
        let (extend, mode) = (
            D2D1_EXTEND_MODE_WRAP,
            D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
        );
        brush(rt, 2, &tile, place(r, cell, cell), extend, mode, opacity)
    }
}

/// Paint `layers` under the card `r`; layer sizes are in image pixels, `scale` maps them to DIPs.
pub(crate) fn paint_shadow(
    rt: &ID2D1RenderTarget,
    r: &D2D_RECT_F,
    radius: f32,
    layers: &[ShadowLayer],
    scale: f32,
    opacity: f32,
) -> Result<()> {
    let [red, green, blue] = SHADOW_RGB.map(|c| c / 255.0);
    for s in layers.iter().filter(|s| s.alpha > 0.0) {
        // Nested outlines whose combined opacity follows the exported blur. Anything nearer to the
        // centre than `-offset_y` is hidden under the card.
        let from = -s.offset_y;
        let step = (s.sigma * 3.0 - from) / SHADOW_BANDS as f32;
        let level = |band: usize| s.alpha_at(from + (band as f32 + 0.5) * step) * opacity;
        for band in 0..SHADOW_BANDS {
            let outer = if band + 1 < SHADOW_BANDS {
                level(band + 1)
            } else {
                0.0
            };
            let color = D2D1_COLOR_F {
                r: red,
                g: green,
                b: blue,
                a: 1.0 - (1.0 - level(band)) / (1.0 - outer),
            };
            let grow = (from + (band + 1) as f32 * step) * scale;
            let dy = s.offset_y * scale;
            let corner = (radius + grow).max(0.0);
            let outline = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: r.left - grow,
                    top: r.top - grow + dy,
                    right: r.right + grow,
                    bottom: r.bottom + grow + dy,
                },
                radiusX: corner,
                radiusY: corner,
            };
            // SAFETY: Caller is between BeginDraw and EndDraw on this render target.
            unsafe {
                let ink = rt.CreateSolidColorBrush(&color, None)?;
                rt.FillRoundedRectangle(&outline, &ink);
            }
        }
    }
    Ok(())
}
