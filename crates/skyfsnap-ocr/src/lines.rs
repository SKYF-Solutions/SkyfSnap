//! Finds the lines of text in a screenshot, in any color and on any background.

/// Pixel box of one line; `right` and `bottom` are exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineBox {
    pub left: usize,
    pub top: usize,
    pub right: usize,
    pub bottom: usize,
}

impl LineBox {
    fn height(&self) -> usize {
        self.bottom - self.top
    }

    fn width(&self) -> usize {
        self.right - self.left
    }

    fn add(&mut self, o: &Self) {
        self.left = self.left.min(o.left);
        self.top = self.top.min(o.top);
        self.right = self.right.max(o.right);
        self.bottom = self.bottom.max(o.bottom);
    }

    fn overlap_y(&self, o: &Self) -> usize {
        self.bottom
            .min(o.bottom)
            .saturating_sub(self.top.max(o.top))
    }
}

/// Brightness step that counts as the edge of a letter.
const EDGE: u8 = 28;
const MAX_LETTER: usize = 160;

pub fn find_lines(luma: &[u8], w: usize, h: usize) -> Vec<LineBox> {
    let shapes = edge_shapes(luma, w, h);
    let (mut letters, marks): (Vec<LineBox>, Vec<LineBox>) =
        shapes.into_iter().partition(|s| s.height() >= 5);
    letters.sort_by_key(|s| s.left);

    // Grow each line to the right, one letter at a time.
    let mut lines: Vec<(LineBox, LineBox)> = Vec::new();
    for letter in letters {
        let best = lines
            .iter_mut()
            .filter(|(line, last)| {
                let (small, big) = minmax(line.height(), letter.height());
                let gap = letter.left.saturating_sub(line.right);
                let overlap = line.overlap_y(&letter).max(last.overlap_y(&letter));
                overlap * 2 > small && big <= small * 4 && gap <= line.height().max(8) * 2
            })
            .max_by_key(|(line, _)| line.overlap_y(&letter));
        match best {
            Some((line, last)) => {
                line.add(&letter);
                *last = letter;
            }
            None => lines.push((letter, letter)),
        }
    }
    let mut lines: Vec<LineBox> = lines.into_iter().map(|(line, _)| line).collect();

    // Accents, dots and commas belong to the nearest line.
    for mark in marks {
        let near = lines
            .iter_mut()
            .filter(|l| mark.left < l.right + l.height() / 2 && mark.right + 2 > l.left)
            .map(|l| {
                let away = mark.top.saturating_sub(l.bottom) + l.top.saturating_sub(mark.bottom);
                (away, l)
            })
            .filter(|(away, l)| *away * 4 <= l.height())
            .min_by_key(|(away, _)| *away);
        if let Some((_, line)) = near {
            line.add(&mark);
        }
    }
    absorb_detached_accents(&mut lines);
    lines.retain(|l| l.width() * 2 >= l.height());

    // Reading order: rows from the top, each from the left.
    lines.sort_by_key(|l| l.top);
    let mut out: Vec<LineBox> = Vec::with_capacity(lines.len());
    while !lines.is_empty() {
        let first = lines[0];
        let (mut row, rest): (Vec<_>, Vec<_>) = lines
            .into_iter()
            .partition(|l| l.overlap_y(&first) * 2 > l.height().min(first.height()));
        row.sort_by_key(|l| l.left);
        out.extend(row);
        lines = rest;
    }
    out
}

/// In large text an accent is tall enough to pass for a letter and starts a line of its own.
fn absorb_detached_accents(lines: &mut Vec<LineBox>) {
    lines.sort_by_key(|l| std::cmp::Reverse(l.height()));
    let mut kept: Vec<LineBox> = Vec::with_capacity(lines.len());
    for small in lines.drain(..) {
        let host = kept.iter_mut().find(|l| {
            let away = small.top.saturating_sub(l.bottom) + l.top.saturating_sub(small.bottom);
            small.height() * 2 <= l.height()
                && away * 5 <= l.height()
                && small.left + 2 >= l.left
                && small.left < l.right + l.height() / 2
                && small.width() <= l.height() * 2
        });
        match host {
            Some(line) => line.add(&small),
            None => kept.push(small),
        }
    }
    *lines = kept;
}

fn minmax(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

/// Boxes around connected edge pixels that could be letters or parts of letters.
fn edge_shapes(luma: &[u8], w: usize, h: usize) -> Vec<LineBox> {
    let mut edge = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let v = luma[y * w + x];
            let right = x + 1 < w && v.abs_diff(luma[y * w + x + 1]) > EDGE;
            let below = y + 1 < h && v.abs_diff(luma[(y + 1) * w + x]) > EDGE;
            edge[y * w + x] = right || below;
        }
    }
    let mut shapes = Vec::new();
    let mut stack = Vec::new();
    for start in 0..w * h {
        if !std::mem::take(&mut edge[start]) {
            continue;
        }
        let (x, y) = (start % w, start / w);
        let mut b = LineBox {
            left: x,
            top: y,
            right: x + 1,
            bottom: y + 1,
        };
        stack.push(start);
        while let Some(at) = stack.pop() {
            let (x, y) = (at % w, at / w);
            b.add(&LineBox {
                left: x,
                top: y,
                right: x + 1,
                bottom: y + 1,
            });
            for ny in y.saturating_sub(1)..(y + 2).min(h) {
                for nx in x.saturating_sub(1)..(x + 2).min(w) {
                    if std::mem::take(&mut edge[ny * w + nx]) {
                        stack.push(ny * w + nx);
                    }
                }
            }
        }
        // The edge pixel sits just before the step, so a letter ends one pixel later.
        b.right = (b.right + 1).min(w);
        b.bottom = (b.bottom + 1).min(h);
        let border = b.height() > MAX_LETTER
            || (b.width() > 12 * b.height() && b.height() <= 6)
            || (b.height() > 14 * b.width());
        if !border {
            shapes.push(b);
        }
    }
    shapes
}
