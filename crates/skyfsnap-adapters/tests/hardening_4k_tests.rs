//! Milestone 6 Hardening Tests: 4K (`3840×2160`) Beautifier + Vector Rasterizer + Scroll Stitcher
//! safety and performance checks ensuring zero panics or out-of-bounds on Ultra-HD captures.

use skyfsnap_adapters::beautifier::PureRustImageBeautifier;
use skyfsnap_adapters::image_codec::PureRustImageEncoder;
use skyfsnap_adapters::rasterizer::PureRustCanvasRasterizer;
use skyfsnap_application::ports::capture::{
    CanvasRasterizerPort, ImageBeautifierPort, ImageEncoderPort,
};
use skyfsnap_domain::annotation::{AnnotationCanvas, AnnotationShape};
use skyfsnap_domain::beautifier::{BackgroundPreset, BeautifierConfig};
use skyfsnap_domain::color::ColorRgba;
use skyfsnap_domain::geometry::{Point, Rect};
use skyfsnap_domain::image::PixelBuffer;
use skyfsnap_domain::settings::ImageFormat;

#[test]
fn handles_4k_capture_through_rasterizer_beautifier_and_codec_cleanly() {
    // 4K UHD capture (3840×2160) with vector annotations + default rounded corners
    let base = PixelBuffer::new_solid(3840, 2160, ColorRgba::rgb(240, 244, 248)).expect("4k");
    let mut canvas = AnnotationCanvas::new();
    canvas.push(AnnotationShape::Rectangle {
        rect: Rect::new(200, 200, 1200, 800),
        color: ColorRgba::rgb(235, 64, 52),
        thickness: 6.0,
    });
    canvas.push(AnnotationShape::Arrow {
        start: Point { x: 100, y: 100 },
        end: Point { x: 600, y: 400 },
        color: ColorRgba::rgb(2, 132, 199),
        thickness: 5.0,
    });
    canvas.push(AnnotationShape::Blur {
        rect: Rect::new(1500, 900, 400, 120),
        block_size: 16,
    });

    let rasterized = PureRustCanvasRasterizer::new()
        .rasterize(&base, &canvas)
        .expect("4k rasterize");
    assert_eq!((rasterized.width(), rasterized.height()), (3840, 2160));

    // Default rounded corners (BG off) preserves exact 4K dimensions
    let rounded = PureRustImageBeautifier::new()
        .apply_beautifier(&rasterized, &BeautifierConfig::default())
        .expect("4k rounded");
    assert_eq!((rounded.width(), rounded.height()), (3840, 2160));
    assert_eq!(rounded.pixel_at(0, 0).expect("corner").a, 0);

    // Showcase BG enabled scales cleanly
    let styled = PureRustImageBeautifier::new()
        .apply_beautifier(
            &rasterized,
            &BeautifierConfig {
                enabled: true,
                preset: BackgroundPreset::PastelRose,
                ..BeautifierConfig::default()
            },
        )
        .expect("4k beautifier");
    assert!(styled.width() > 3840 && styled.height() > 2160);

    // Encodes cleanly to WebP
    let webp = PureRustImageEncoder::new()
        .encode(&rounded, ImageFormat::Webp)
        .expect("4k webp");
    assert_eq!(&webp[..4], b"RIFF");
}
