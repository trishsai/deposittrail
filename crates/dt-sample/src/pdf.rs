//! A very small PDF writer: Helvetica text, lines and one kind of scanned page. No dates or
//! random ids are written, so the same input gives the same bytes.

use crate::base::Rng;

pub const HEIGHT: f64 = 792.0;

const REGULAR: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];
const BOLD: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611, 975, 722, 722, 722, 722, 667,
    611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556,
    278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
];

fn width(text: &str, size: f64, bold: bool) -> f64 {
    let table = if bold { &BOLD } else { &REGULAR };
    let units: u32 = text
        .chars()
        .map(|c| u32::from(table.get((c as usize).wrapping_sub(32)).copied().unwrap_or(556)))
        .sum();
    f64::from(units) * size / 1000.0
}

/// One page, drawn with coordinates from the top left.
#[derive(Default)]
pub struct Page {
    ops: Vec<u8>,
}

impl Page {
    fn text_at(&mut self, x: f64, y: f64, size: f64, bold: bool, grey: f64, text: &str) {
        let font = if bold { "F2" } else { "F1" };
        let head = format!("BT /{font} {size:.1} Tf {grey:.2} g {x:.2} {:.2} Td (", HEIGHT - y);
        self.ops.extend_from_slice(head.as_bytes());
        for b in crate::base::windows_1252(text) {
            if matches!(b, b'(' | b')' | b'\\') {
                self.ops.push(b'\\');
            }
            self.ops.push(b);
        }
        self.ops.extend_from_slice(b") Tj ET\n");
    }
    pub fn text(&mut self, x: f64, y: f64, size: f64, text: &str) {
        self.text_at(x, y, size, false, 0.12, text);
    }
    pub fn muted(&mut self, x: f64, y: f64, size: f64, text: &str) {
        self.text_at(x, y, size, false, 0.45, text);
    }
    pub fn bold(&mut self, x: f64, y: f64, size: f64, text: &str) {
        self.text_at(x, y, size, true, 0.12, text);
    }
    /// Text ending at `right`.
    pub fn right(&mut self, right: f64, y: f64, size: f64, bold: bool, text: &str) {
        self.text_at(right - width(text, size, bold), y, size, bold, 0.12, text);
    }
    pub fn rule(&mut self, x1: f64, x2: f64, y: f64, grey: f64) {
        let y = HEIGHT - y;
        self.ops.extend_from_slice(
            format!("{grey:.2} G 0.7 w {x1:.2} {y:.2} m {x2:.2} {y:.2} l S\n").as_bytes(),
        );
    }
    pub fn band(&mut self, x: f64, y: f64, w: f64, h: f64, grey: f64) {
        self.ops.extend_from_slice(
            format!("{grey:.2} g {x:.2} {:.2} {w:.2} {h:.2} re f\n", HEIGHT - y - h).as_bytes(),
        );
    }
}

fn assemble(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
    let mut out = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(b"\nendstream");
    out
}

pub fn document(pages: &[Page]) -> Vec<u8> {
    let font = |name: &str| {
        format!("<< /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding >>")
            .into_bytes()
    };
    let kids: Vec<String> = (0..pages.len()).map(|i| format!("{} 0 R", 5 + i * 2)).collect();
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), pages.len())
            .into_bytes(),
        font("Helvetica"),
        font("Helvetica-Bold"),
    ];
    for (i, p) in pages.iter().enumerate() {
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>",
                6 + i * 2
            )
            .into_bytes(),
        );
        objects.push(stream("", &p.ops));
    }
    assemble(&objects)
}

// ---- The scanned page: text drawn into a grey picture, so there is no text to extract. ----

const PX_W: usize = 1275;
const PX_H: usize = 1650;

/// Strokes on a grid 4 wide and 6 tall. Points are `xy` digit pairs; spaces separate strokes.
fn glyph(c: char) -> &'static str {
    match c {
        'A' => "06 02 20 42 46|04 44",
        'B' => "00 06 36 45 44 33 03|00 30 41 42 33",
        'C' => "41 30 10 01 05 16 36 45",
        'D' => "00 06 26 44 42 20 00",
        'E' => "40 00 06 46|03 33",
        'F' => "40 00 06|03 33",
        'G' => "41 30 10 01 05 16 36 45 43 23",
        'H' => "00 06|40 46|03 43",
        'I' => "10 30|20 26|16 36",
        'J' => "40 45 36 16 05",
        'K' => "00 06|40 04|22 46",
        'L' => "00 06 46",
        'M' => "06 00 23 40 46",
        'N' => "06 00 46 40",
        'O' => "10 30 41 45 36 16 05 01 10",
        'P' => "06 00 30 41 42 33 03",
        'Q' => "10 30 41 45 36 16 05 01 10|24 46",
        'R' => "06 00 30 41 42 33 03|23 46",
        'S' => "41 30 10 01 02 13 33 44 45 36 16 05",
        'T' => "00 40|20 26",
        'U' => "00 05 16 36 45 40",
        'V' => "00 26 40",
        'W' => "00 16 23 36 40",
        'X' => "00 46|40 06",
        'Y' => "00 23 40|23 26",
        'Z' => "00 40 06 46",
        '0' => "10 30 41 45 36 16 05 01 10",
        '1' => "11 20 26|16 36",
        '2' => "01 10 30 41 42 06 46",
        '3' => "01 10 30 41 42 33 13|33 44 45 36 16 05",
        '4' => "36 30 04 44",
        '5' => "40 00 03 33 44 45 36 16 05",
        '6' => "40 20 02 05 16 36 45 44 33 03",
        '7' => "00 40 16",
        '8' => "10 30 41 42 33 13 02 01 10|13 04 05 16 36 45 44 33",
        '9' => "43 13 02 01 10 30 41 44 26 06",
        '$' => "41 30 10 01 02 13 33 44 45 36 16 05|20 26",
        '.' => "15 16 26 25 15",
        ',' => "25 26 17",
        '-' => "13 33",
        '/' => "06 40",
        ':' => "21 22|24 25",
        '#' => "10 06|30 26|02 42|04 44",
        '&' => "46 11 10 20 31 03 05 16 26 44",
        '%' => "06 40|00 11|35 46",
        _ => "",
    }
}

struct Canvas {
    px: Vec<u8>,
}

impl Canvas {
    fn line(&mut self, a: (f64, f64), b: (f64, f64), half: f64) {
        let pad = half + 2.0;
        let (x0, x1) = ((a.0.min(b.0) - pad) as usize, (a.0.max(b.0) + pad) as usize);
        let (y0, y1) = ((a.1.min(b.1) - pad) as usize, (a.1.max(b.1) + pad) as usize);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len2 = dx * dx + dy * dy;
        for y in y0..=y1.min(PX_H - 1) {
            for x in x0..=x1.min(PX_W - 1) {
                let (px, py) = (x as f64, y as f64);
                let t = if len2 == 0.0 {
                    0.0
                } else {
                    (((px - a.0) * dx + (py - a.1) * dy) / len2).clamp(0.0, 1.0)
                };
                let (ex, ey) = (px - a.0 - t * dx, py - a.1 - t * dy);
                let cover = (half + 0.5 - (ex * ex + ey * ey).sqrt()).clamp(0.0, 1.0);
                let ink = 235.0 - cover * 205.0;
                let cell = &mut self.px[y * PX_W + x];
                if cover > 0.0 {
                    *cell = (*cell).min(ink as u8);
                }
            }
        }
    }
    /// `size` is the capital height in pixels. A slight slope imitates a page fed askew.
    fn text(&mut self, x: f64, y: f64, size: f64, heavy: bool, text: &str) {
        let unit = size / 6.0;
        let half = size * if heavy { 0.085 } else { 0.058 };
        let mut at = x;
        for c in text.chars() {
            for stroke in glyph(c.to_ascii_uppercase()).split('|') {
                let points: Vec<(f64, f64)> = stroke
                    .split(' ')
                    .filter_map(|p| {
                        let mut it = p.bytes().map(|b| f64::from(b - b'0'));
                        let (gx, gy) = (it.next()?, it.next()?);
                        let px = at + gx * unit * 0.95;
                        Some((px, y + gy * unit + (px - 600.0) * 0.004))
                    })
                    .collect();
                for w in points.windows(2) {
                    self.line(w[0], w[1], half);
                }
            }
            at += unit * if c == ' ' { 4.2 } else { 5.6 };
        }
    }
}

fn run_length(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < data.len() {
        let mut run = 1;
        while run < 128 && i + run < data.len() && data[i + run] == data[i] {
            run += 1;
        }
        if run > 1 {
            out.push((257 - run) as u8);
            out.push(data[i]);
            i += run;
        } else {
            let mut n = 1;
            while n < 128 && i + n < data.len() && data.get(i + n) != data.get(i + n + 1) {
                n += 1;
            }
            out.push((n - 1) as u8);
            out.extend_from_slice(&data[i..i + n]);
            i += n;
        }
    }
    out.push(128);
    out
}

/// A picture-only page. `lines` are (x, y, capital height, heavy, text) in pixels at 150 dpi.
pub fn scan(seed: u32, lines: &[(f64, f64, f64, bool, String)], rules: &[f64]) -> Vec<u8> {
    let mut canvas = Canvas { px: vec![235; PX_W * PX_H] };
    for (x, y, size, heavy, text) in lines {
        canvas.text(*x, *y, *size, *heavy, text);
    }
    for &y in rules {
        canvas.line((110.0, y - 2.0), (1165.0, y + 2.2), 0.8);
    }
    // Paper specks.
    let mut rng = Rng::new(seed, "scan");
    for _ in 0..900 {
        let at = rng.range(0, (PX_W * PX_H - 1) as i64) as usize;
        canvas.px[at] = canvas.px[at].saturating_sub(rng.range(20, 90) as u8);
    }
    let image = run_length(&canvas.px);
    let content = b"q 612 0 0 792 0 0 cm /Im0 Do Q\n";
    assemble(&[
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>".to_vec(),
        stream(
            &format!("/Type /XObject /Subtype /Image /Width {PX_W} /Height {PX_H} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /RunLengthDecode"),
            &image,
        ),
        stream("", content),
    ])
}
