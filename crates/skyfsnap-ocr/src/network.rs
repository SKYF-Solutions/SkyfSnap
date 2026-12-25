//! Reader and runner for Tesseract's LSTM network files.

static MODEL: &[u8] = include_bytes!("../model/vie.lstm");
/// One entry per network output, separated by line breaks.
static CHARS: &str = include_str!("../model/vie.chars");

/// A stack of `depth` images: `data[(y * width + x) * depth + channel]`.
pub struct Plane {
    height: usize,
    width: usize,
    depth: usize,
    data: Vec<f32>,
}

impl Plane {
    pub fn new(height: usize, width: usize, depth: usize, data: Vec<f32>) -> Self {
        debug_assert_eq!(data.len(), height * width * depth);
        Self {
            height,
            width,
            depth,
            data,
        }
    }

    fn at(&self, y: usize, x: usize) -> &[f32] {
        let i = (y * self.width + x) * self.depth;
        &self.data[i..i + self.depth]
    }

    fn map(&self, depth: usize, mut f: impl FnMut(&[f32], &mut [f32])) -> Self {
        let mut data = vec![0.0; self.height * self.width * depth];
        for (src, dst) in self
            .data
            .chunks_exact(self.depth)
            .zip(data.chunks_exact_mut(depth))
        {
            f(src, dst);
        }
        Self::new(self.height, self.width, depth, data)
    }

    fn mirrored(mut self) -> Self {
        for y in 0..self.height {
            for x in 0..self.width / 2 {
                let a = (y * self.width + x) * self.depth;
                let b = (y * self.width + self.width - 1 - x) * self.depth;
                for c in 0..self.depth {
                    self.data.swap(a + c, b + c);
                }
            }
        }
        self
    }

    fn transposed(&self) -> Self {
        let mut data = Vec::with_capacity(self.data.len());
        for x in 0..self.width {
            for y in 0..self.height {
                data.extend_from_slice(self.at(y, x));
            }
        }
        Self::new(self.width, self.height, self.depth, data)
    }
}

/// Weights with the bias of each output in the last column.
struct Matrix {
    inputs: usize,
    rows: Vec<f32>,
}

impl Matrix {
    fn outputs(&self) -> usize {
        self.rows.len() / (self.inputs + 1)
    }

    /// `head` and `tail` together form the input.
    fn apply(&self, head: &[f32], tail: &[f32], out: &mut [f32]) {
        for (row, out) in self.rows.chunks_exact(self.inputs + 1).zip(out) {
            let (a, rest) = row.split_at(head.len());
            let (b, bias) = rest.split_at(tail.len());
            *out = dot(a, head) + dot(b, tail) + bias[0];
        }
    }
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    let (a8, a_rest) = a.as_chunks::<8>();
    let (b8, b_rest) = b.as_chunks::<8>();
    let mut sums = [0.0f32; 8];
    for (a, b) in a8.iter().zip(b8) {
        for i in 0..8 {
            sums[i] += a[i] * b[i];
        }
    }
    let rest: f32 = a_rest.iter().zip(b_rest).map(|(a, b)| a * b).sum();
    sums.iter().sum::<f32>() + rest
}

struct Lstm {
    /// Cell input, input gate, forget gate, output gate.
    gates: [Matrix; 4],
    /// Keep only the state after the last step of each row.
    summary: bool,
}

impl Lstm {
    fn run(&self, input: &Plane) -> Plane {
        let n = self.gates[0].outputs();
        let width = if self.summary { 1 } else { input.width };
        let mut data = Vec::with_capacity(input.height * width * n);
        let mut now: [Vec<f32>; 4] = std::array::from_fn(|_| vec![0.0; n]);
        for y in 0..input.height {
            let mut state = vec![0.0f32; n];
            let mut out = vec![0.0f32; n];
            for x in 0..input.width {
                for (gate, now) in self.gates.iter().zip(&mut now) {
                    gate.apply(input.at(y, x), &out, now);
                }
                for i in 0..n {
                    let kept = state[i] * sigmoid(now[2][i]);
                    let added = now[0][i].tanh() * sigmoid(now[1][i]);
                    state[i] = (kept + added).clamp(-100.0, 100.0);
                    out[i] = state[i].tanh() * sigmoid(now[3][i]);
                }
                if !self.summary {
                    data.extend_from_slice(&out);
                }
            }
            if self.summary {
                data.extend_from_slice(&out);
            }
        }
        Plane::new(input.height, width, n, data)
    }
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

enum Layer {
    Input,
    Series(Vec<Layer>),
    /// Collect the neighbours within this reach (x, y).
    Convolve(usize, usize),
    /// Largest value of each block of this size (x, y).
    MaxPool(usize, usize),
    /// Run right to left.
    Mirrored(Vec<Layer>),
    /// Run top to bottom.
    Transposed(Vec<Layer>),
    Lstm(Lstm),
    Tanh(Matrix),
    Softmax(Matrix),
}

pub struct Network(Layer);

impl Network {
    pub fn vietnamese() -> Option<Self> {
        Reader(MODEL).layer().map(Self)
    }

    /// Probabilities of every character, for every third pixel column.
    pub fn run(&self, image: &Plane) -> Plane {
        run(&self.0, image)
    }
}

fn run_all(layers: &[Layer], input: &Plane) -> Plane {
    let mut layers = layers.iter();
    let mut out = match layers.next() {
        Some(first) => run(first, input),
        None => Plane::new(0, 0, 1, Vec::new()),
    };
    for layer in layers {
        out = run(layer, &out);
    }
    out
}

fn run(layer: &Layer, input: &Plane) -> Plane {
    match layer {
        Layer::Input => input.map(input.depth, |a, b| b.copy_from_slice(a)),
        Layer::Series(layers) => run_all(layers, input),
        Layer::Convolve(rx, ry) => convolve(input, *rx, *ry),
        Layer::MaxPool(sx, sy) => max_pool(input, *sx, *sy),
        Layer::Mirrored(layers) => {
            let flipped = input
                .map(input.depth, |a, b| b.copy_from_slice(a))
                .mirrored();
            run_all(layers, &flipped).mirrored()
        }
        Layer::Transposed(layers) => run_all(layers, &input.transposed()).transposed(),
        Layer::Lstm(lstm) => lstm.run(input),
        Layer::Tanh(m) => input.map(m.outputs(), |a, b| {
            m.apply(a, &[], b);
            b.iter_mut().for_each(|v| *v = v.tanh());
        }),
        Layer::Softmax(m) => input.map(m.outputs(), |a, b| {
            m.apply(a, &[], b);
            let top = b.iter().copied().fold(f32::MIN, f32::max);
            b.iter_mut().for_each(|v| *v = (*v - top).exp());
            let sum: f32 = b.iter().sum();
            b.iter_mut().for_each(|v| *v /= sum);
        }),
    }
}

fn convolve(input: &Plane, rx: usize, ry: usize) -> Plane {
    let depth = input.depth * (2 * rx + 1) * (2 * ry + 1);
    let mut data = Vec::with_capacity(input.height * input.width * depth);
    for y in 0..input.height {
        for x in 0..input.width {
            for nx in x..=x + 2 * rx {
                for ny in y..=y + 2 * ry {
                    let inside = nx >= rx && ny >= ry;
                    if inside && nx - rx < input.width && ny - ry < input.height {
                        data.extend_from_slice(input.at(ny - ry, nx - rx));
                    } else {
                        // Outside the image is blank paper.
                        data.extend((0..input.depth).map(|_| 1.0));
                    }
                }
            }
        }
    }
    Plane::new(input.height, input.width, depth, data)
}

fn max_pool(input: &Plane, sx: usize, sy: usize) -> Plane {
    let (height, width) = (input.height / sy, input.width / sx);
    let mut data = Vec::with_capacity(height * width * input.depth);
    for y in 0..height {
        for x in 0..width {
            let from = data.len();
            data.extend_from_slice(input.at(y * sy, x * sx));
            for i in 1..sx * sy {
                let other = input.at(y * sy + i / sx, x * sx + i % sx);
                for (best, v) in data[from..].iter_mut().zip(other) {
                    *best = best.max(*v);
                }
            }
        }
    }
    Plane::new(height, width, input.depth, data)
}

struct Reader(&'static [u8]);

impl Reader {
    fn bytes(&mut self, n: usize) -> Option<&'static [u8]> {
        let (head, tail) = self.0.split_at_checked(n)?;
        self.0 = tail;
        Some(head)
    }

    fn size(&mut self) -> Option<usize> {
        let b = self.bytes(4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    }

    fn string(&mut self) -> Option<&'static [u8]> {
        let n = self.size()?;
        self.bytes(n)
    }

    fn layer(&mut self) -> Option<Layer> {
        self.bytes(1)?;
        let kind = self.string()?;
        self.bytes(2)?;
        let own_rates = self.size()? & 64 != 0;
        self.bytes(12)?;
        self.string()?;
        Some(match kind {
            b"Input" => {
                self.bytes(20)?;
                Layer::Input
            }
            b"Convolve" => Layer::Convolve(self.size()?, self.size()?),
            b"Maxpool" => Layer::MaxPool(self.size()?, self.size()?),
            b"LSTM" | b"SummLSTM" => {
                self.bytes(4)?;
                Layer::Lstm(Lstm {
                    gates: [
                        self.matrix()?,
                        self.matrix()?,
                        self.matrix()?,
                        self.matrix()?,
                    ],
                    summary: kind == b"SummLSTM",
                })
            }
            b"Tanh" => Layer::Tanh(self.matrix()?),
            b"Softmax" => Layer::Softmax(self.matrix()?),
            _ => {
                let count = self.size()?;
                let layers = (0..count)
                    .map(|_| self.layer())
                    .collect::<Option<Vec<_>>>()?;
                if own_rates {
                    let n = self.size()?;
                    self.bytes(n * 4)?;
                }
                match kind {
                    b"Series" => Layer::Series(layers),
                    b"RTLReversed" => Layer::Mirrored(layers),
                    b"XYTranspose" => Layer::Transposed(layers),
                    _ => return None,
                }
            }
        })
    }

    fn matrix(&mut self) -> Option<Matrix> {
        self.bytes(1)?;
        let (outputs, columns) = (self.size()?, self.size()?);
        self.bytes(1)?;
        let weights = self.bytes(outputs * columns)?;
        let scales = self.size().and_then(|n| self.bytes(n * 8))?;
        let mut rows = Vec::with_capacity(weights.len());
        for (row, scale) in weights.chunks_exact(columns).zip(scales.as_chunks::<8>().0) {
            let scale = f64::from_le_bytes(*scale) as f32;
            rows.extend(row.iter().map(|&w| f32::from(w as i8) * scale));
        }
        Some(Matrix {
            inputs: columns - 1,
            rows,
        })
    }
}

pub struct Char {
    pub text: &'static str,
    pub probability: f32,
    /// First and last column where the network sees it.
    pub from: usize,
    pub to: usize,
}

/// Most likely character of each column, with repeats and blanks removed.
pub fn decode(columns: &Plane) -> Vec<Char> {
    let chars: Vec<&'static str> = CHARS.lines().collect();
    let mut out: Vec<Char> = Vec::new();
    let mut last = usize::MAX;
    for x in 0..columns.width {
        let (best, &p) = columns
            .at(0, x)
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap_or((usize::MAX, &0.0));
        let text = chars.get(best).copied().unwrap_or_default();
        if best == last {
            if let (false, Some(c)) = (text.is_empty(), out.last_mut()) {
                c.probability = c.probability.max(p);
                c.to = x;
            }
        } else if !text.is_empty() {
            out.push(Char {
                text,
                probability: p,
                from: x,
                to: x,
            });
        }
        last = best;
    }
    out
}
