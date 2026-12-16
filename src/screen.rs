//! A simple cell grid and a renderer that only redraws what changed.

use std::io::{self, Write};

use crossterm::style::{Attribute, Color, Print, SetAttribute, SetBackgroundColor, SetForegroundColor};
use crossterm::terminal::{self, BeginSynchronizedUpdate, EndSynchronizedUpdate};
use crossterm::{cursor, queue};

pub const BOLD: u8 = 1;
pub const DIM: u8 = 2;
pub const ITALIC: u8 = 4;
pub const UNDERLINE: u8 = 8;
pub const INVERSE: u8 = 16;

#[derive(Clone, PartialEq, Debug)]
pub struct Cell {
    pub ch: char,
    /// Extra characters (combining marks) that belong to this cell.
    pub extra: Option<Box<str>>,
    /// The right half of a double-width character: nothing is printed here.
    pub wide_cont: bool,
    pub fg: Color,
    pub bg: Color,
    pub attrs: u8,
}

impl Cell {
    pub const fn plain(ch: char, fg: Color, bg: Color) -> Self {
        Cell { ch, extra: None, wide_cont: false, fg, bg, attrs: 0 }
    }
}

pub const BLANK: Cell = Cell::plain(' ', Color::Reset, Color::Reset);

#[derive(Clone)]
pub struct Grid {
    pub w: u16,
    pub h: u16,
    pub cells: Vec<Cell>,
}

impl Grid {
    pub fn new(w: u16, h: u16) -> Self {
        Grid { w, h, cells: vec![BLANK; w as usize * h as usize] }
    }

    pub fn put(&mut self, x: i32, y: i32, ch: char, fg: Color) {
        if x >= 0 && y >= 0 && (x as u16) < self.w && (y as u16) < self.h {
            self.cells[y as usize * self.w as usize + x as usize] = Cell::plain(ch, fg, Color::Reset);
        }
    }

    pub fn text(&mut self, x: i32, y: i32, s: &str, fg: Color) {
        for (i, ch) in s.chars().enumerate() {
            self.put(x + i as i32, y, ch, fg);
        }
    }

    /// Copy `other` into this grid with its top-left corner at row `y`.
    pub fn blit(&mut self, other: &Grid, y: u16) {
        let w = self.w.min(other.w) as usize;
        for row in 0..other.h {
            let ty = y + row;
            if ty >= self.h {
                break;
            }
            let src = row as usize * other.w as usize;
            let dst = ty as usize * self.w as usize;
            self.cells[dst..dst + w].clone_from_slice(&other.cells[src..src + w]);
        }
    }
}

/// Remembers the last frame so only changed cells are written.
#[derive(Default)]
pub struct Screen {
    prev: Option<Grid>,
}

impl Screen {
    pub fn invalidate(&mut self) {
        self.prev = None;
    }

    /// Draw `g`, then park the cursor at `cursor` (col, row) and show it, or
    /// keep it hidden when `cursor` is None.
    pub fn flush(&mut self, g: Grid, cursor_at: Option<(u16, u16)>, out: &mut impl Write) -> io::Result<()> {
        let full = match &self.prev {
            Some(p) => p.w != g.w || p.h != g.h,
            None => true,
        };
        queue!(out, BeginSynchronizedUpdate, cursor::Hide)?;
        if full {
            queue!(out, SetAttribute(Attribute::Reset), terminal::Clear(terminal::ClearType::All))?;
        }
        let mut last_fg = None;
        let mut last_bg = None;
        let mut last_attrs = None;
        for y in 0..g.h {
            let mut cursor_ok = false;
            for x in 0..g.w {
                let idx = y as usize * g.w as usize + x as usize;
                let cell = &g.cells[idx];
                if cell.wide_cont {
                    // Covered by the wide character to its left; the cursor
                    // already moved past it if that one was printed.
                    continue;
                }
                let changed = full || self.prev.as_ref().map(|p| p.cells[idx] != *cell).unwrap_or(true);
                if !changed {
                    cursor_ok = false;
                    continue;
                }
                if !cursor_ok {
                    queue!(out, cursor::MoveTo(x, y))?;
                    cursor_ok = true;
                }
                if last_attrs != Some(cell.attrs) {
                    queue!(out, SetAttribute(Attribute::Reset))?;
                    last_fg = None;
                    last_bg = None;
                    for (bit, attr) in [
                        (BOLD, Attribute::Bold),
                        (DIM, Attribute::Dim),
                        (ITALIC, Attribute::Italic),
                        (UNDERLINE, Attribute::Underlined),
                        (INVERSE, Attribute::Reverse),
                    ] {
                        if cell.attrs & bit != 0 {
                            queue!(out, SetAttribute(attr))?;
                        }
                    }
                    last_attrs = Some(cell.attrs);
                }
                if last_fg != Some(cell.fg) {
                    queue!(out, SetForegroundColor(cell.fg))?;
                    last_fg = Some(cell.fg);
                }
                if last_bg != Some(cell.bg) {
                    queue!(out, SetBackgroundColor(cell.bg))?;
                    last_bg = Some(cell.bg);
                }
                queue!(out, Print(cell.ch))?;
                if let Some(extra) = &cell.extra {
                    queue!(out, Print(extra))?;
                }
            }
        }
        queue!(out, SetAttribute(Attribute::Reset))?;
        if let Some((x, y)) = cursor_at {
            queue!(out, cursor::MoveTo(x, y), cursor::Show)?;
        }
        queue!(out, EndSynchronizedUpdate)?;
        out.flush()?;
        self.prev = Some(g);
        Ok(())
    }
}
