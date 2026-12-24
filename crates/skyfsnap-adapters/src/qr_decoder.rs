//! Cross-platform pure-Rust QR Code decoder (`PureRustQrDecoder`) powered by `rqrr`.
//! Zero native C/C++ dependencies; small enough for the release size budget.

use skyfsnap_application::error::AppResult;
use skyfsnap_application::ports::utilities::QrDecoderPort;
use skyfsnap_domain::image::PixelBuffer;

#[derive(Default)]
pub struct PureRustQrDecoder;

impl PureRustQrDecoder {
    pub fn new() -> Self {
        Self
    }
}

impl QrDecoderPort for PureRustQrDecoder {
    fn decode_qr_codes(&self, image: &PixelBuffer) -> AppResult<Vec<String>> {
        let w = image.width() as usize;
        let h = image.height() as usize;
        let bgra = image.bgra_bytes();

        let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| {
            let idx = (y * w + x) * 4;
            let b = u32::from(bgra[idx]);
            let g = u32::from(bgra[idx + 1]);
            let r = u32::from(bgra[idx + 2]);
            // Standard BT.601 luma
            ((77 * r + 150 * g + 29 * b) >> 8) as u8
        });

        let grids = prepared.detect_grids();
        let mut results = Vec::new();
        for grid in grids {
            if let Ok((_meta, content)) = grid.decode() {
                if !content.is_empty() && !results.contains(&content) {
                    results.push(content);
                }
            }
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_image_returns_empty_qr_list_without_error() {
        let img = PixelBuffer::from_bgra(64, 64, 64 * 4, vec![255u8; 64 * 64 * 4]).expect("buf");
        let codes = PureRustQrDecoder::new().decode_qr_codes(&img).expect("ok");
        assert!(codes.is_empty());
    }

    /// "https://skyf.vn/snap?tieng=Viet&n=0123456789", error correction level M.
    const QR: [&str; 33] = [
        "#######.....##..##.##.##..#######",
        "#.....#..#..######..#.#.#.#.....#",
        "#.###.#.#.#..#.#.####..#..#.###.#",
        "#.###.#.##.##.#.#..######.#.###.#",
        "#.###.#.###.#..#..#..#..#.#.###.#",
        "#.....#.#.#.#.###...#.#...#.....#",
        "#######.#.#.#.#.#.#.#.#.#.#######",
        "........#.###.##..#..#..#........",
        "#.#####..#..####.#..#.###.#####..",
        "#.#.#..#......#.#.##.#.##.##.####",
        ".#.##########..#..#..#..##..#.#..",
        ".###.#.#.###..#.#....###....###.#",
        ".#..###..##....#..#..#......##.##",
        "..#..#.####..#####..#.######.#.##",
        ".###.##.....#.....##..#.###.####.",
        ".#.###..##...#..#..###..####..#..",
        "##.#.###..##..#.##.##..###.###..#",
        ".##.##....##.########..#.###.##.#",
        "..##########.#.###..#.#..#.##.##.",
        "#.#.##..###....####.....##.####.#",
        ".#.####...#.#...#...####....##.#.",
        "#...##.#########..#....#####..#.#",
        "#.....##.##.#..##...#.#....##.##.",
        "#.##...##.###..#.....###.###..#..",
        "###.#.##..#....###....#.######.##",
        "........#....##...#######...#.#.#",
        "#######...#..#.##.#..#.##.#.#.#..",
        "#.....#.##..###.#..######...###..",
        "#.###.#.##...###..##.#..######.#.",
        "#.###.#.##.#######..####.#..#.#.#",
        "#.###.#.##.#..#..#.#......##.##..",
        "#.....#..##.#.#.#.######.#..#.#..",
        "#######.#.#..##..#.#..#.#.##.#.#.",
    ];

    fn render(damaged: impl Fn(usize, usize) -> bool) -> PixelBuffer {
        const CELL: usize = 6;
        const QUIET: usize = 4;
        let side = (QR.len() + 2 * QUIET) * CELL;
        let mut px = vec![255_u8; side * side * 4];
        for y in 0..QR.len() * CELL {
            for x in 0..QR.len() * CELL {
                let (row, col) = (y / CELL, x / CELL);
                if (QR[row].as_bytes()[col] == b'#') != damaged(row, col) {
                    let at = ((y + QUIET * CELL) * side + x + QUIET * CELL) * 4;
                    px[at..at + 3].fill(0);
                }
            }
        }
        PixelBuffer::from_bgra(side as u32, side as u32, side as u32 * 4, px).expect("buf")
    }

    #[test]
    fn reads_a_code_even_when_part_of_it_is_damaged() {
        let expected = ["https://skyf.vn/snap?tieng=Viet&n=0123456789"];
        let decoder = PureRustQrDecoder::new();
        let clean = decoder.decode_qr_codes(&render(|_, _| false)).expect("ok");
        assert_eq!(clean, expected);
        // Only the error correction can recover these flipped modules.
        let hurt = render(|row, col| (12..15).contains(&row) && (12..17).contains(&col));
        assert_eq!(decoder.decode_qr_codes(&hurt).expect("ok"), expected);
    }
}
