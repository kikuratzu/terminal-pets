//! Species, variants (colours / coat patterns) and the pet itself.

use crossterm::style::Color;

use crate::pixel::{Palette, Pattern};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Species {
    Cat = 0,
    Dog = 1,
    Axolotl = 2,
}

impl Species {
    pub const ALL: [Species; 3] = [Species::Cat, Species::Dog, Species::Axolotl];

    pub fn name(self) -> &'static str {
        match self {
            Species::Cat => "cat",
            Species::Dog => "dog",
            Species::Axolotl => "axolotl",
        }
    }

    /// Accepts the obvious spellings, plurals and a few common misspellings.
    pub fn parse(s: &str) -> Option<Species> {
        match s.to_ascii_lowercase().as_str() {
            "cat" | "cats" | "kitty" | "kitten" | "c" => Some(Species::Cat),
            "dog" | "dogs" | "puppy" | "pup" | "doggo" | "d" => Some(Species::Dog),
            "axolotl" | "axolotls" | "axo" | "lotl" | "axelotl" | "axelottle" | "axolottle"
            | "axolotle" | "axelotle" | "a" => Some(Species::Axolotl),
            _ => None,
        }
    }

    /// Cells per tick while strolling.
    pub fn walk_speed(self) -> f32 {
        match self {
            Species::Cat => 0.35,
            Species::Dog => 0.45,
            Species::Axolotl => 0.2,
        }
    }

    /// Chance to go after a thrown ball.
    pub fn playfulness(self) -> f32 {
        match self {
            Species::Cat => 0.6,
            Species::Dog => 1.0,
            Species::Axolotl => 0.35,
        }
    }

    pub fn names(self) -> &'static [&'static str] {
        match self {
            Species::Cat => &[
                "Luna", "Milo", "Oliver", "Nala", "Mochi", "Tofu", "Pixel", "Biscuit", "Pumpkin",
                "Socks", "Salem", "Ziggy", "Miso", "Cleo", "Whiskers",
            ],
            Species::Dog => &[
                "Max", "Buddy", "Bella", "Rocky", "Daisy", "Charlie", "Cooper", "Lucy", "Bear",
                "Waffles", "Pepper", "Rex", "Nugget", "Biscuit", "Scout",
            ],
            Species::Axolotl => &[
                "Axel", "Lotl", "Bubbles", "Gilly", "Squishy", "Noodle", "Pinky", "Sunny",
            ],
        }
    }
}

/// How a pet is coloured. Colours are 256-colour palette indices, which work
/// in practically every modern terminal.
#[derive(Clone, Copy, Debug)]
pub enum Coat {
    Solid(u8),
    /// Rows from the top / bottom of the sprite get their own colour
    /// (siamese points, husky & corgi bellies, axolotl gills).
    Bands { top: u8, top_rows: usize, body: u8, bottom: u8, bottom_rows: usize },
    /// Irregular patches cycling through the given colours (calico).
    Patches(&'static [u8]),
    /// Base colour with scattered spots (dalmatian).
    Spots { base: u8, spot: u8 },
}

#[derive(Debug)]
pub struct Variant {
    pub species: Species,
    pub key: &'static str,
    pub desc: &'static str,
    pub coat: Coat,
    pub eyes: Option<u8>,
    /// Colours for the pixel-art style.
    pub pix: Palette,
}

impl Variant {
    /// The "main" colour, used for name tags etc.
    pub fn main_color(&self) -> Color {
        Color::AnsiValue(match self.coat {
            Coat::Solid(c) => c,
            Coat::Bands { body, .. } => body,
            Coat::Patches(p) => p[0],
            Coat::Spots { base, .. } => base,
        })
    }

    /// Colour of one character of the sprite.
    pub fn color_at(&self, ch: char, row: usize, col: usize, rows: usize, seed: u64) -> Color {
        if ch == 'o' {
            if let Some(e) = self.eyes {
                return Color::AnsiValue(e);
            }
        }
        let c = match self.coat {
            Coat::Solid(c) => c,
            Coat::Bands { top, top_rows, body, bottom, bottom_rows } => {
                if row < top_rows {
                    top
                } else if row + bottom_rows >= rows {
                    bottom
                } else {
                    body
                }
            }
            Coat::Patches(p) => {
                let h = hash(col as u64 / 3, row as u64 / 2, seed);
                p[(h % p.len() as u64) as usize]
            }
            Coat::Spots { base, spot } => {
                if hash(col as u64, row as u64, seed) % 4 == 0 {
                    spot
                } else {
                    base
                }
            }
        };
        Color::AnsiValue(c)
    }
}

fn hash(a: u64, b: u64, seed: u64) -> u64 {
    let mut x = a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ seed;
    x ^= x >> 31;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 29;
    x
}

pub static VARIANTS: &[Variant] = &[
    // ── cats ──
    Variant { species: Species::Cat, key: "ginger", desc: "orange tabby", coat: Coat::Solid(208), eyes: Some(70), pix: Palette { body: 0xe8913a, dark: 0xb5651f, light: 0xf7d6a8, eye: 0x2b1d14, nose: 0xf28ca0, pink: 0xf2a6b8, gill: 0, stripe: Some(0xc0661f), pattern: Pattern::Solid } },
    Variant { species: Species::Cat, key: "black", desc: "black cat with yellow eyes", coat: Coat::Solid(241), eyes: Some(226), pix: Palette { body: 0x4a4a55, dark: 0x2e2e36, light: 0x6a6a78, eye: 0xf5d63d, nose: 0xc87890, pink: 0xc87890, gill: 0, stripe: None, pattern: Pattern::Solid } },
    Variant { species: Species::Cat, key: "white", desc: "fluffy white cat with blue eyes", coat: Coat::Solid(255), eyes: Some(75), pix: Palette { body: 0xf0f0f0, dark: 0xb8b8c4, light: 0xffffff, eye: 0x4a90e2, nose: 0xf28ca0, pink: 0xf2a6b8, gill: 0, stripe: None, pattern: Pattern::Solid } },
    Variant { species: Species::Cat, key: "calico", desc: "orange, white and black patches", coat: Coat::Patches(&[208, 255, 241]), eyes: Some(70), pix: Palette { body: 0xf2eee6, dark: 0xb5651f, light: 0xffffff, eye: 0x2b1d14, nose: 0xf28ca0, pink: 0xf2a6b8, gill: 0, stripe: None, pattern: Pattern::Patches(&[0xf2eee6, 0xe8913a, 0x3a3a40]) } },
    Variant {
        species: Species::Cat,
        key: "siamese",
        desc: "cream with dark points",
        coat: Coat::Bands { top: 94, top_rows: 1, body: 230, bottom: 94, bottom_rows: 1 },
        eyes: Some(39), pix: Palette { body: 0xf0e2c4, dark: 0x5b4030, light: 0xfff4de, eye: 0x3b8de0, nose: 0x6b4a3a, pink: 0xd9a0a8, gill: 0, stripe: None, pattern: Pattern::Points(0x6b4a38) },
    },
    // ── dogs ──
    Variant { species: Species::Dog, key: "golden", desc: "golden retriever", coat: Coat::Solid(178), eyes: None, pix: Palette { body: 0xe2ad4c, dark: 0xb58232, light: 0xf5d98e, eye: 0x2b1d14, nose: 0x2a1e1e, pink: 0xe0707e, gill: 0, stripe: Some(0xcf9a3c), pattern: Pattern::Solid } },
    Variant { species: Species::Dog, key: "chocolate", desc: "chocolate labrador", coat: Coat::Solid(130), eyes: None, pix: Palette { body: 0x7a4a2b, dark: 0x54311a, light: 0xa0704a, eye: 0x1a1010, nose: 0x1a1010, pink: 0xe0707e, gill: 0, stripe: Some(0x65391f), pattern: Pattern::Solid } },
    Variant {
        species: Species::Dog,
        key: "husky",
        desc: "grey & white husky with icy eyes",
        coat: Coat::Bands { top: 245, top_rows: 0, body: 245, bottom: 255, bottom_rows: 2 },
        eyes: Some(45), pix: Palette { body: 0x8c929c, dark: 0x5d636c, light: 0xf2f2f2, eye: 0x66c8f5, nose: 0x222222, pink: 0xe0707e, gill: 0, stripe: Some(0x5d636c), pattern: Pattern::Solid },
    },
    Variant { species: Species::Dog, key: "dalmatian", desc: "white with black spots", coat: Coat::Spots { base: 255, spot: 239 }, eyes: None, pix: Palette { body: 0xf2f2f2, dark: 0x3a3a3a, light: 0xffffff, eye: 0x222222, nose: 0x222222, pink: 0xe0707e, gill: 0, stripe: None, pattern: Pattern::Spots(0x2a2a2a) } },
    Variant {
        species: Species::Dog,
        key: "corgi",
        desc: "orange & cream corgi",
        coat: Coat::Bands { top: 172, top_rows: 0, body: 172, bottom: 230, bottom_rows: 2 },
        eyes: None, pix: Palette { body: 0xe38a32, dark: 0xb5651f, light: 0xf8e8cc, eye: 0x2b1d14, nose: 0x222222, pink: 0xe0707e, gill: 0, stripe: Some(0xc9741f), pattern: Pattern::Solid },
    },
    // ── axolotl ──
    Variant {
        species: Species::Axolotl,
        key: "pink",
        desc: "pink axolotl with frilly gills",
        coat: Coat::Bands { top: 204, top_rows: 1, body: 218, bottom: 218, bottom_rows: 0 },
        eyes: Some(89), pix: Palette { body: 0xf5a8c4, dark: 0xc85a82, light: 0xfcd6e2, eye: 0x2a1420, nose: 0x2a1420, pink: 0xe0457b, gill: 0xe0457b, stripe: None, pattern: Pattern::Solid },
    },
];

pub fn variants_of(species: Species) -> impl Iterator<Item = &'static Variant> {
    VARIANTS.iter().filter(move |v| v.species == species)
}

pub fn find_variant(species: Species, key: &str) -> Option<&'static Variant> {
    let key = key.to_ascii_lowercase();
    variants_of(species).find(|v| v.key == key)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Walk,
    Run,
    Stand,
    Sit,
    Sleep,
    Happy,
}

pub struct Pet {
    pub variant: &'static Variant,
    pub name: String,
    /// Horizontal centre of the sprite.
    pub x: f32,
    /// 0 = front row, higher = further back (drawn higher up and behind).
    pub lane: u16,
    pub facing_left: bool,
    pub state: State,
    pub timer: u32,
    pub anim: u32,
    pub chasing: bool,
    pub label_ttl: u32,
    pub seed: u64,
}

impl Pet {
    pub fn species(&self) -> Species {
        self.variant.species
    }
}
