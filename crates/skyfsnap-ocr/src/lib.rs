//! Offline Vietnamese text recognition. Windows has no Vietnamese OCR language, so this crate runs
//! the small Vietnamese network of the Tesseract project (`model/`, Apache 2.0) in plain Rust.

#![forbid(unsafe_code)]

mod lines;
mod network;

use lines::{find_lines, LineBox};
use network::{Network, Plane};

#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    /// Left, top, right, bottom in image pixels.
    pub bounds: [u32; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub words: Vec<Word>,
    /// Mean probability of the characters read, from 0 to 1.
    pub confidence: f32,
}

impl Line {
    pub fn text(&self) -> String {
        let words: Vec<&str> = self.words.iter().map(|w| w.text.as_str()).collect();
        words.join(" ")
    }
}

/// Lines read with less certainty are icons, pictures or noise.
const MIN_CONFIDENCE: f32 = 0.75;
/// Height of the images the network was trained on.
const NET_HEIGHT: usize = 36;

/// Read all text in a greyscale image. `luma` holds `width * height` bytes, row by row.
pub fn read_text(luma: &[u8], width: usize, height: usize) -> Vec<Line> {
    if width == 0 || height == 0 || luma.len() < width * height {
        return Vec::new();
    }
    let boxes = find_lines(luma, width, height);
    let Some(network) = (!boxes.is_empty()).then(Network::vietnamese).flatten() else {
        return Vec::new();
    };
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(8)
        .min(boxes.len());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut read: Vec<(usize, Line)> = std::thread::scope(|scope| {
        let work = || {
            let mut out = Vec::new();
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(b) = boxes.get(i) else { return out };
                if let Some(line) = read_line(&network, luma, width, height, b) {
                    out.push((i, line));
                }
            }
        };
        let helpers: Vec<_> = (1..threads)
            .filter_map(|_| std::thread::Builder::new().spawn_scoped(scope, work).ok())
            .collect();
        let mut all = work();
        for helper in helpers {
            all.extend(helper.join().unwrap_or_default());
        }
        all
    });
    read.sort_by_key(|(i, _)| *i);
    read.into_iter().map(|(_, line)| line).collect()
}

fn read_line(net: &Network, luma: &[u8], w: usize, h: usize, b: &LineBox) -> Option<Line> {
    let text_h = (b.bottom - b.top) as f32;
    let pad = text_h * PAD;
    let scale = NET_HEIGHT as f32 / (text_h + 2.0 * pad);
    let left = b.left as f32;
    let top = b.top as f32 - pad;
    let right = b.right as f32;
    let plane = normalise(luma, w, h, (left, top, right), scale, b)?;
    let columns = net.run(&plane);

    let to_x = |step: usize| (left + (step * 3) as f32 / scale).clamp(0.0, w as f32) as u32;
    let mut words = Vec::new();
    let mut word = String::new();
    let (mut from, mut to) = (0, 0);
    let (mut sure, mut count) = (0.0, 0);
    let mut flush = |word: &mut String, from: usize, to: usize| {
        if !word.is_empty() {
            let x0 = to_x(from.saturating_sub(1)).min(w as u32 - 1);
            words.push(Word {
                text: std::mem::take(word),
                bounds: [x0, b.top as u32, to_x(to + 2).max(x0 + 1), b.bottom as u32],
            });
        }
    };
    for c in network::decode(&columns) {
        if c.text == " " {
            flush(&mut word, from, to);
            continue;
        }
        if word.is_empty() {
            from = c.from;
        }
        to = c.to;
        word.push_str(c.text);
        sure += c.probability;
        count += 1;
    }
    flush(&mut word, from, to);
    let confidence = sure / count.max(1) as f32;
    // Icons come out as stray symbols.
    let has_text = words.iter().any(|w| w.text.contains(char::is_alphanumeric));
    (has_text && confidence >= MIN_CONFIDENCE).then_some(Line { words, confidence })
}

/// Space above and below a line, as a share of its height. Blank space at the ends of a line makes
/// the network see dots there, so those get none.
const PAD: f32 = 0.2;

/// Cut out a line, scale it to the network's height and stretch it to black text on white.
fn normalise(
    luma: &[u8],
    w: usize,
    h: usize,
    (left, top, right): (f32, f32, f32),
    scale: f32,
    b: &LineBox,
) -> Option<Plane> {
    let mut hist = [0u32; 256];
    for y in b.top..b.bottom {
        for &v in &luma[y * w + b.left..y * w + b.right] {
            hist[v as usize] += 1;
        }
    }
    let total: u32 = hist.iter().sum();
    let level = |share: f32| {
        let mut left = (total as f32 * share) as i64;
        hist.iter()
            .position(|&n| {
                left -= i64::from(n);
                left < 0
            })
            .unwrap_or(255) as f32
    };
    let (dark, mid, light) = (level(0.02), level(0.5), level(0.98));
    if light - dark < 12.0 {
        return None;
    }
    // Text covers less than half of its box, so the median is the background.
    let inverted = mid - dark < light - mid;
    let (ink, paper) = if inverted { (light, mid) } else { (dark, mid) };

    let width = (((right - left) * scale).round() as usize).clamp(9, 6000);
    let mut data = vec![0.0; width * NET_HEIGHT];
    // Average several samples per output pixel when shrinking.
    let n = (1.0 / scale).ceil().clamp(1.0, 6.0) as usize;
    let sample = |x: f32, y: f32| -> f32 {
        if x < b.left as f32 - 1.0 || y < 0.0 || y > h as f32 || x > b.right as f32 + 1.0 {
            return paper;
        }
        let (x, y) = ((x - 0.5).max(0.0), (y - 0.5).max(0.0));
        let (x0, y0) = ((x as usize).min(w - 1), (y as usize).min(h - 1));
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (fx, fy) = (x.fract(), y.fract());
        let at = |x: usize, y: usize| f32::from(luma[y * w + x]);
        let upper = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
        let lower = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
        upper * (1.0 - fy) + lower * fy
    };
    for (i, out) in data.iter_mut().enumerate() {
        let (px, py) = ((i % width) as f32, (i / width) as f32);
        let mut sum = 0.0;
        for sy in 0..n {
            for sx in 0..n {
                let dx = (sx as f32 + 0.5) / n as f32;
                let dy = (sy as f32 + 0.5) / n as f32;
                sum += sample(left + (px + dx) / scale, top + (py + dy) / scale);
            }
        }
        let v = sum / (n * n) as f32;
        *out = ((v - ink) / (paper - ink) * 2.0 - 1.0).clamp(-1.0, 1.0);
    }
    Some(Plane::new(NET_HEIGHT, width, 1, data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_without_text_read_as_nothing() {
        assert!(read_text(&[], 0, 0).is_empty());
        assert!(read_text(&[255; 64 * 64], 64, 64).is_empty());
        let ramp: Vec<u8> = (0..200 * 100).map(|i| (i % 200) as u8).collect();
        assert!(read_text(&ramp, 200, 100).is_empty());
    }

    #[test]
    fn noise_of_any_size_is_handled() {
        let mut seed = 7u32;
        for (w, h) in [(1, 1), (2, 90), (90, 2), (37, 41), (300, 120)] {
            let noise: Vec<u8> = (0..w * h)
                .map(|_| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (seed >> 24) as u8
                })
                .collect();
            for line in read_text(&noise, w, h) {
                for word in line.words {
                    let [left, top, right, bottom] = word.bounds;
                    assert!(left < right && right <= w as u32);
                    assert!(top < bottom && bottom <= h as u32);
                }
            }
        }
    }
}
