//! Pixel-art sprites. Each terminal cell shows two pixels stacked vertically
//! using the half-block characters `▀` / `▄` with separate foreground and
//! background colours.
//!
//! The art lives in `assets/pixel_pets.txt` as letter grids (see the header
//! of that file). Outlines and blink frames are generated here.

use std::sync::OnceLock;

use crossterm::style::Color;

use crate::pet::{Species, Variant};
use crate::sprites::Pose;

const SRC: &str = include_str!("../assets/pixel_pets.txt");

/// One sprite: `w` x `h` pixels, each a palette letter or 0 for transparent.
#[derive(Clone)]
pub struct PixSprite {
    pub w: usize,
    pub h: usize,
    px: Vec<u8>,
    flipped: bool,
}

impl PixSprite {
    pub fn get(&self, x: usize, y: usize) -> u8 {
        self.px[y * self.w + x]
    }

    /// Height in terminal rows.
    pub fn rows(&self) -> usize {
        self.h / 2
    }

    /// Colour of pixel (x, y), or None if transparent.
    pub fn color(&self, v: &Variant, x: usize, y: usize, seed: u64) -> Option<Color> {
        let key = self.get(x, y);
        if key == 0 {
            return None;
        }
        // Patterns are computed in unflipped coordinates so spots don't jump
        // around when the pet turns.
        let sx = if self.flipped { self.w - 1 - x } else { x };
        Some(to_color(v.pix.rgb(key, sx, y, self.h, seed)))
    }
}

fn parse() -> Vec<(String, Vec<Vec<u8>>)> {
    let mut out: Vec<(String, Vec<Vec<u8>>)> = Vec::new();
    for line in SRC.lines() {
        let line = line.trim_end();
        if line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('@') {
            out.push((name.trim().to_string(), Vec::new()));
        } else if !line.trim().is_empty() {
            if let Some(last) = out.last_mut() {
                last.1.push(line.bytes().map(|b| if b == b'.' { 0 } else { b }).collect());
            }
        }
    }
    out
}

/// Pad by one pixel, draw a 'K' outline around every shape (except under the
/// feet, which stand on the ground), and pad the top so the height is even
/// (two pixels per terminal row).
fn finish(rows: &[Vec<u8>], flip: bool) -> PixSprite {
    let iw = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    let w = iw + 2;
    // Pixels: top outline + art + (later dropped) bottom outline.
    let full_h = rows.len() + 2;
    let top_pad = (full_h - 1) % 2;
    let h = full_h + top_pad;
    let mut g = vec![0u8; w * h];
    for (y, r) in rows.iter().enumerate() {
        for (x, &c) in r.iter().enumerate() {
            g[(y + 1 + top_pad) * w + x + 1] = c;
        }
    }
    let mut o = g.clone();
    for y in 0..h {
        for x in 0..w {
            if g[y * w + x] != 0 {
                continue;
            }
            let filled = |xx: isize, yy: isize| {
                xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h && g[yy as usize * w + xx as usize] != 0
            };
            let (xi, yi) = (x as isize, y as isize);
            if filled(xi + 1, yi) || filled(xi - 1, yi) || filled(xi, yi + 1) || filled(xi, yi - 1) {
                o[y * w + x] = b'K';
            }
        }
    }
    // Drop the outline row under the feet.
    let h = h - 1;
    o.truncate(w * h);
    if flip {
        for y in 0..h {
            o[y * w..(y + 1) * w].reverse();
        }
    }
    PixSprite { w, h, px: o, flipped: flip }
}

pub struct PixBank {
    // [species][facing: 0 right, 1 left][pose]
    sprites: Vec<[Vec<PixSprite>; 2]>,
}

impl PixBank {
    pub fn new() -> Self {
        let raw = parse();
        let try_find = |species: Species, pose: &str| -> Option<Vec<Vec<u8>>> {
            let key = format!("{} {}", species.name(), pose);
            raw.iter().find(|(n, _)| *n == key).map(|(_, r)| r.clone())
        };
        let find = |species: Species, pose: &str| -> Vec<Vec<u8>> {
            try_find(species, pose).unwrap_or_else(|| {
                panic!("pixel sprite '{} {pose}' missing from assets/pixel_pets.txt", species.name())
            })
        };
        // Optional frames fall back to a required one.
        let find_or = |species: Species, pose: &str, fallback: &str| try_find(species, pose).unwrap_or_else(|| find(species, fallback));
        let sprites = Species::ALL
            .iter()
            .map(|&s| {
                let sit = find(s, "sit");
                // Blink: a tall eye closes to a line at its bottom pixel.
                let blink: Vec<Vec<u8>> = sit
                    .iter()
                    .enumerate()
                    .map(|(y, r)| {
                        r.iter()
                            .enumerate()
                            .map(|(x, &c)| {
                                let below = sit.get(y + 1).and_then(|n| n.get(x)).copied();
                                match c {
                                    b'W' => b'B',
                                    b'E' if below == Some(b'E') => b'B',
                                    b'E' => b'D',
                                    c => c,
                                }
                            })
                            .collect()
                    })
                    .collect();
                // Same order as Pose.
                let arts = [
                    find(s, "walk0"),
                    find(s, "walk1"),
                    find_or(s, "walk2", "walk0"),
                    find_or(s, "walk3", "walk1"),
                    sit,
                    find_or(s, "sit2", "sit"),
                    blink,
                    find_or(s, "happy", "sit"),
                    find(s, "sleep"),
                    find_or(s, "sleep2", "sleep"),
                    find_or(s, "stretch", "walk0"),
                    find_or(s, "scratch0", "sit"),
                    find_or(s, "scratch1", "sit"),
                    find_or(s, "play0", "walk0"),
                    find_or(s, "play1", "walk1"),
                ];
                let right = arts.iter().map(|a| finish(a, false)).collect();
                let left = arts.iter().map(|a| finish(a, true)).collect();
                [right, left]
            })
            .collect();
        PixBank { sprites }
    }

    pub fn get(&self, species: Species, facing_left: bool, pose: Pose) -> &PixSprite {
        &self.sprites[species as usize][facing_left as usize][pose as usize]
    }
}

// ───────────────────────────── colours ─────────────────────────────

/// How the coat colour is varied across the body.
#[derive(Clone, Copy, Debug)]
pub enum Pattern {
    Solid,
    /// Blotches of these colours over the body (calico).
    Patches(&'static [u32]),
    /// Small spots of this colour (dalmatian).
    Spots(u32),
    /// Darker ears, head-top, tail and paws (siamese).
    Points(u32),
}

/// Pixel-mode palette of one variant, as 0xRRGGBB.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub body: u32,
    pub dark: u32,
    pub light: u32,
    pub eye: u32,
    pub nose: u32,
    pub pink: u32,
    pub gill: u32,
    /// Tabby stripes / saddle (`S` pixels). None: same as the body.
    pub stripe: Option<u32>,
    pub pattern: Pattern,
}

impl Palette {
    fn rgb(&self, key: u8, x: usize, y: usize, h: usize, seed: u64) -> u32 {
        match key {
            b'S' if self.stripe.is_some() => self.stripe.unwrap_or(self.body),
            b'B' | b'S' => match self.pattern {
                Pattern::Solid => self.body,
                Pattern::Patches(cols) => cols[(hash(x as u64 / 2, y as u64 / 2, seed) % cols.len() as u64) as usize],
                Pattern::Spots(spot) => {
                    if hash(x as u64, y as u64, seed) % 6 == 0 {
                        spot
                    } else {
                        self.body
                    }
                }
                Pattern::Points(p) => {
                    if y < 4 || y + 2 >= h {
                        p
                    } else {
                        self.body
                    }
                }
            },
            b'D' => self.dark,
            b'L' => self.light,
            b'E' => self.eye,
            b'N' => self.nose,
            b'P' => self.pink,
            b'G' => self.gill,
            b'W' => 0xfafafa,
            b'K' => darken(self.body, 0.35),
            _ => 0xff00ff,
        }
    }
}

fn hash(a: u64, b: u64, seed: u64) -> u64 {
    let mut x = a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ seed;
    x ^= x >> 31;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 29;
    x
}

fn darken(c: u32, f: f32) -> u32 {
    let ch = |s: u32| (((c >> s) & 0xff) as f32 * f) as u32;
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

/// Whether the terminal understands 24-bit colour.
pub fn truecolor() -> bool {
    static TC: OnceLock<bool> = OnceLock::new();
    *TC.get_or_init(|| {
        let ct = std::env::var("COLORTERM").unwrap_or_default().to_ascii_lowercase();
        if ct.contains("truecolor") || ct.contains("24bit") {
            return true;
        }
        let tp = std::env::var("TERM_PROGRAM").unwrap_or_default();
        matches!(tp.as_str(), "iTerm.app" | "WezTerm" | "vscode" | "ghostty" | "Hyper" | "Tabby")
            || std::env::var_os("WT_SESSION").is_some() // Windows Terminal
            || std::env::var("TERM").unwrap_or_default().contains("kitty")
    })
}

pub fn to_color(rgb: u32) -> Color {
    let (r, g, b) = ((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
    if truecolor() {
        Color::Rgb { r, g, b }
    } else {
        Color::AnsiValue(to_ansi256(r, g, b))
    }
}

/// Nearest colour in the xterm 256-colour palette.
fn to_ansi256(r: u8, g: u8, b: u8) -> u8 {
    const LEVELS: [i32; 6] = [0, 95, 135, 175, 215, 255];
    let idx = |v: u8| -> usize {
        let v = v as i32;
        (0..6).min_by_key(|&i| (LEVELS[i] - v).abs()).unwrap()
    };
    let (ri, gi, bi) = (idx(r), idx(g), idx(b));
    let cube = 16 + 36 * ri + 6 * gi + bi;
    let dist = |a: (i32, i32, i32)| {
        let (dr, dg, db) = (a.0 - r as i32, a.1 - g as i32, a.2 - b as i32);
        dr * dr + dg * dg + db * db
    };
    let cube_d = dist((LEVELS[ri], LEVELS[gi], LEVELS[bi]));
    let avg = (r as i32 + g as i32 + b as i32) / 3;
    let gi_ = ((avg - 8).max(0) / 10).min(23);
    let gv = 8 + gi_ * 10;
    let grey_d = dist((gv, gv, gv));
    if grey_d < cube_d {
        (232 + gi_) as u8
    } else {
        cube as u8
    }
}

/// ANSI escape for a colour, for plain printing (used by `pet list`).
pub fn ansi(color: Color, background: bool) -> String {
    let base = if background { 48 } else { 38 };
    match color {
        Color::Rgb { r, g, b } => format!("\x1b[{base};2;{r};{g};{b}m"),
        Color::AnsiValue(n) => format!("\x1b[{base};5;{n}m"),
        _ => String::new(),
    }
}

/// Render a pixel sprite as lines of half-block text with escape codes.
pub fn sprite_lines(v: &Variant, pose: Pose) -> Vec<String> {
    let bank = PixBank::new();
    let s = bank.get(v.species, false, pose);
    (0..s.rows())
        .map(|row| {
            let mut line = String::new();
            for x in 0..s.w {
                let top = s.color(v, x, row * 2, 7);
                let bot = s.color(v, x, row * 2 + 1, 7);
                match (top, bot) {
                    (None, None) => line.push(' '),
                    (Some(t), None) => line.push_str(&format!("{}▀\x1b[0m", ansi(t, false))),
                    (None, Some(b)) => line.push_str(&format!("{}▄\x1b[0m", ansi(b, false))),
                    (Some(t), Some(b)) => line.push_str(&format!("{}{}▀\x1b[0m", ansi(t, false), ansi(b, true))),
                }
            }
            line
        })
        .collect()
}
