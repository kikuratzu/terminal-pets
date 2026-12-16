//! ASCII-art sprites. Every sprite is drawn facing RIGHT; the left-facing
//! version is produced at startup by mirroring.

use crate::pet::Species;

/// The poses a pet can be drawn in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pose {
    Walk0,
    Walk1,
    Walk2,
    Walk3,
    Sit,
    /// Sitting with the tail (or gills) moved: alternated with `Sit`.
    Sit2,
    Blink,
    Happy,
    Sleep,
    /// Sleeping, breathing in: alternated with `Sleep`.
    Sleep2,
    Stretch,
    Scratch0,
    Scratch1,
    /// Crouched, ready to pounce on the yarn.
    Play0,
    /// Paw swipe at the yarn.
    Play1,
}

impl Pose {
    pub const ALL: [Pose; 15] = [
        Pose::Walk0,
        Pose::Walk1,
        Pose::Walk2,
        Pose::Walk3,
        Pose::Sit,
        Pose::Sit2,
        Pose::Blink,
        Pose::Happy,
        Pose::Sleep,
        Pose::Sleep2,
        Pose::Stretch,
        Pose::Scratch0,
        Pose::Scratch1,
        Pose::Play0,
        Pose::Play1,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Pose::Walk0 => "walk 1",
            Pose::Walk1 => "walk 2",
            Pose::Walk2 => "walk 3",
            Pose::Walk3 => "walk 4",
            Pose::Sit => "sit",
            Pose::Sit2 => "sit (tail)",
            Pose::Blink => "blink",
            Pose::Happy => "happy",
            Pose::Sleep => "sleep",
            Pose::Sleep2 => "sleep (breathing)",
            Pose::Stretch => "stretch",
            Pose::Scratch0 => "scratch 1",
            Pose::Scratch1 => "scratch 2",
            Pose::Play0 => "play (crouch)",
            Pose::Play1 => "play (swipe)",
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

type Art = &'static [&'static str];

struct RawFrames {
    walk0: Art,
    walk1: Art,
    sit: Art,
    blink: Art,
    sleep: Art,
}

// ───────────────────────────── cat ─────────────────────────────

const CAT: RawFrames = RawFrames {
    walk0: &[
        r"         /\_/\  ",
        r" \______( o.o ) ",
        r"  (______\_w_/  ",
        r"   /_/  \_\     ",
    ],
    walk1: &[
        r"         /\_/\  ",
        r" /______( o.o ) ",
        r"  (______\_w_/  ",
        r"   \_\  /_/     ",
    ],
    sit: &[
        r"   /\_/\  ",
        r"  ( o.o ) ",
        r"   > ^ <  ",
        r"  /     \   (",
        r" (_|   |_)__)",
    ],
    blink: &[
        r"   /\_/\  ",
        r"  ( -.- ) ",
        r"   > ^ <  ",
        r"  /     \   (",
        r" (_|   |_)__)",
    ],
    sleep: &[
        r"   /\_/\_______  ",
        r"  ( -.-        ) ",
        r"   `-----------'~",
    ],
};

// ───────────────────────────── dog ─────────────────────────────

const DOG: RawFrames = RawFrames {
    walk0: &[
        r"          ,--.    ",
        r" \_______/  o `--O",
        r"  (_________.___/ ",
        r"   /_/    \_\     ",
    ],
    walk1: &[
        r"          ,--.    ",
        r" /_______/  o `--O",
        r"  (_________.___/ ",
        r"   \_\    /_/     ",
    ],
    sit: &[
        r"  __     __  ",
        r" /  \___/  \ ",
        r" \_/ o o \_/ ",
        r"    \_Y_/    ",
        r"   /     \   ",
        r"  (_|   |_)~~",
    ],
    blink: &[
        r"  __     __  ",
        r" /  \___/  \ ",
        r" \_/ - - \_/ ",
        r"    \_Y_/    ",
        r"   /     \   ",
        r"  (_|   |_)~~",
    ],
    sleep: &[
        r"     ___________   ",
        r"  ,-'  -_-      \  ",
        r" (O______________)~",
    ],
};

// ─────────────────────────── axolotl ───────────────────────────

const AXOLOTL: RawFrames = RawFrames {
    walk0: &[
        r"          \\|//   ",
        r" ~-._____( o  o ) ",
        r"   `-.______ u _/ ",
        r"     /_/  \_\     ",
    ],
    walk1: &[
        r"          \\|//   ",
        r" ~-._____( o  o ) ",
        r"   `-.______ u _/ ",
        r"     \_\  /_/     ",
    ],
    sit: &[
        r" \\|       |// ",
        r"   \_.---._/   ",
        r"  =( o   o )=  ",
        r"    \  u  /    ",
        r"  ~~`-----'    ",
    ],
    blink: &[
        r" \\|       |// ",
        r"   \_.---._/   ",
        r"  =( -   - )=  ",
        r"    \  u  /    ",
        r"  ~~`-----'    ",
    ],
    sleep: &[
        r" \\|.---.|//          ",
        r"   ( -   - )_________ ",
        r"    `--u--'__________)~",
    ],
};

fn raw(species: Species) -> &'static RawFrames {
    match species {
        Species::Cat => &CAT,
        Species::Dog => &DOG,
        Species::Axolotl => &AXOLOTL,
    }
}

/// A ready-to-draw sprite. `None` cells are transparent.
#[derive(Clone, Debug)]
pub struct Sprite {
    pub w: usize,
    pub h: usize,
    pub cells: Vec<Vec<Option<char>>>,
}

fn mirror_char(c: char) -> char {
    match c {
        '/' => '\\',
        '\\' => '/',
        '(' => ')',
        ')' => '(',
        '<' => '>',
        '>' => '<',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '`' => '\'',
        '\'' => '`',
        ',' => ',',
        other => other,
    }
}

fn build(art: Art, flip: bool) -> Sprite {
    let w = art.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let cells = art
        .iter()
        .map(|line| {
            let mut row: Vec<char> = line.chars().collect();
            row.resize(w, ' ');
            if flip {
                row.reverse();
                for c in row.iter_mut() {
                    *c = mirror_char(*c);
                }
            }
            // Spaces between the first and last visible char are opaque, so
            // overlapping pets do not bleed through each other.
            let first = row.iter().position(|c| *c != ' ');
            let last = row.iter().rposition(|c| *c != ' ');
            row.iter()
                .enumerate()
                .map(|(i, &c)| match (first, last) {
                    (Some(f), Some(l)) if i >= f && i <= l => Some(c),
                    _ => None,
                })
                .collect()
        })
        .collect::<Vec<_>>();
    Sprite { w, h: art.len(), cells }
}

/// All sprites of all species, both facings, built once.
pub struct Bank {
    // [species][facing: 0 = right, 1 = left][pose]
    sprites: Vec<[Vec<Sprite>; 2]>,
}

impl Bank {
    pub fn new() -> Self {
        let sprites = Species::ALL
            .iter()
            .map(|&s| {
                let r = raw(s);
                // Same order as Pose; the ASCII art has fewer frames, so
                // some poses reuse others.
                let arts = [
                    r.walk0, r.walk1, r.walk0, r.walk1, r.sit, r.sit, r.blink, r.sit, r.sleep, r.sleep, r.walk0, r.sit,
                    r.blink, r.walk0, r.walk1,
                ];
                let right = arts.iter().map(|a| build(a, false)).collect();
                let left = arts.iter().map(|a| build(a, true)).collect();
                [right, left]
            })
            .collect();
        Bank { sprites }
    }

    pub fn get(&self, species: Species, facing_left: bool, pose: Pose) -> &Sprite {
        &self.sprites[species as usize][facing_left as usize][pose.index()]
    }
}
