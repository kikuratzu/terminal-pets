//! The playground: world simulation, rendering and the event loop.

use std::io::{self, Write};
use std::time::{Duration, Instant};

use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers,
    MouseButton, MouseEventKind,
};
use crossterm::style::{Color, Print, ResetColor, SetBackgroundColor, SetForegroundColor};
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::{cursor, execute, queue};

use crate::pet::{variants_of, Pet, Species, State, Variant, VARIANTS};
use crate::pixel::PixBank;
use crate::rng::Rng;
use crate::sprites::{Bank, Pose, Sprite};

const TICK: Duration = Duration::from_millis(80);
const LANES: u16 = 3;
const HELP: &str = " pet · [c]at [d]og [a]xolotl [b]all [x] remove [n]ames [s]tyle [h]ide help [q]uit · click a pet to pet it ";

/// How pets are drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    /// Pixel art made of half-block characters (default).
    Pixel,
    /// Classic ASCII art.
    Ascii,
}

pub struct Ball {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    ttl: u32,
}

struct Particle {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    ch: char,
    color: Color,
    ttl: u32,
}

#[derive(Clone, Copy, PartialEq)]
struct Cell {
    ch: char,
    fg: Color,
    bg: Color,
}

const BLANK: Cell = Cell { ch: ' ', fg: Color::Reset, bg: Color::Reset };

struct Grid {
    w: u16,
    h: u16,
    cells: Vec<Cell>,
}

impl Grid {
    fn new(w: u16, h: u16) -> Self {
        Grid { w, h, cells: vec![BLANK; w as usize * h as usize] }
    }

    fn put(&mut self, x: i32, y: i32, ch: char, fg: Color) {
        if x >= 0 && y >= 0 && (x as u16) < self.w && (y as u16) < self.h {
            self.cells[y as usize * self.w as usize + x as usize] = Cell { ch, fg, bg: Color::Reset };
        }
    }

    fn text(&mut self, x: i32, y: i32, s: &str, fg: Color) {
        for (i, ch) in s.chars().enumerate() {
            self.put(x + i as i32, y, ch, fg);
        }
    }
}

pub struct App {
    w: u16,
    h: u16,
    pets: Vec<Pet>,
    ball: Option<Ball>,
    particles: Vec<Particle>,
    rng: Rng,
    bank: Bank,
    pix: PixBank,
    style: Style,
    show_help: bool,
    show_names: bool,
    tick: u64,
    prev: Option<Grid>,
}

impl App {
    pub fn new(requests: &[(&'static Variant, Option<String>)], style: Style) -> io::Result<Self> {
        let (w, h) = terminal::size()?;
        let mut app = App {
            w,
            h,
            pets: Vec::new(),
            ball: None,
            particles: Vec::new(),
            rng: Rng::new(),
            bank: Bank::new(),
            pix: PixBank::new(),
            style,
            show_help: true,
            show_names: false,
            tick: 0,
            prev: None,
        };
        for (variant, name) in requests {
            app.spawn(variant, name.clone());
        }
        Ok(app)
    }

    fn floor(&self) -> i32 {
        self.h as i32 - 2
    }

    pub fn spawn(&mut self, variant: &'static Variant, name: Option<String>) {
        let species = variant.species;
        let name = name.unwrap_or_else(|| {
            // Prefer a name that is not already taken.
            for _ in 0..10 {
                let n = *self.rng.pick(species.names());
                if !self.pets.iter().any(|p| p.name == n) {
                    return n.to_string();
                }
            }
            self.rng.pick(species.names()).to_string()
        });
        // Try a few random spots and keep the one furthest from other pets
        // in the same lane, so new arrivals don't pile on top of each other.
        let margin = 10.0;
        let span = (self.w as f32 - 2.0 * margin).max(1.0);
        let mut best = (f32::MIN, 0.0, 0u16);
        for _ in 0..12 {
            let x = margin + self.rng.f32() * span;
            let lane = self.rng.range(0, LANES as u32 - 1) as u16;
            let gap = self
                .pets
                .iter()
                .map(|p| (p.x - x).abs() + if p.lane == lane { 0.0 } else { 6.0 })
                .fold(f32::MAX, f32::min);
            if gap > best.0 {
                best = (gap, x, lane);
            }
        }
        let pet = Pet {
            variant,
            name,
            x: best.1,
            lane: best.2,
            facing_left: self.rng.chance(0.5),
            state: State::Walk,
            timer: self.rng.range(20, 80),
            anim: self.rng.range(0, 100),
            chasing: false,
            label_ttl: 40,
            seed: self.rng.next_u64(),
        };
        self.pets.push(pet);
    }

    fn spawn_random_of(&mut self, species: Species) {
        let vs: Vec<_> = variants_of(species).collect();
        let v = *self.rng.pick(&vs);
        self.spawn(v, None);
    }

    fn throw_ball(&mut self, x: Option<f32>, y: Option<f32>) {
        let x = x.unwrap_or_else(|| 4.0 + self.rng.f32() * (self.w as f32 - 8.0));
        let y = y.unwrap_or(if self.show_help { 2.0 } else { 1.0 });
        let vx = (self.rng.f32() - 0.5) * 3.0;
        self.ball = Some(Ball { x, y, vx, vy: 0.0, ttl: 400 });
        for i in 0..self.pets.len() {
            let p = self.pets[i].species().playfulness();
            let asleep = self.pets[i].state == State::Sleep;
            let p = if asleep { p * 0.4 } else { p };
            if self.rng.chance(p) {
                self.pets[i].chasing = true;
            }
        }
    }

    fn pose_for(&self, pet: &Pet) -> Pose {
        match pet.state {
            State::Walk | State::Run => {
                // Legs follow the distance travelled, so feet don't slide.
                let step = if pet.state == State::Run { 1.0 } else { 1.5 };
                if ((pet.x / step) as i64) % 2 == 0 {
                    Pose::Walk0
                } else {
                    Pose::Walk1
                }
            }
            State::Stand => Pose::Walk0,
            State::Sit | State::Happy => {
                if pet.anim % 45 < 3 {
                    Pose::Blink
                } else {
                    Pose::Sit
                }
            }
            State::Sleep => Pose::Sleep,
        }
    }

    fn sprite_for(&self, pet: &Pet) -> &Sprite {
        self.bank.get(pet.species(), pet.facing_left, self.pose_for(pet))
    }

    /// The pet's on-screen box in terminal cells: (left, top, width, height).
    fn bbox(&self, pet: &Pet) -> (i32, i32, i32, i32) {
        let pose = self.pose_for(pet);
        let (w, h) = match self.style {
            Style::Ascii => {
                let s = self.bank.get(pet.species(), pet.facing_left, pose);
                (s.w, s.h)
            }
            Style::Pixel => {
                let s = self.pix.get(pet.species(), pet.facing_left, pose);
                (s.w, s.rows())
            }
        };
        let bottom = self.floor() - pet.lane as i32;
        (pet.x.round() as i32 - w as i32 / 2, bottom - h as i32 + 1, w as i32, h as i32)
    }

    fn next_state(&mut self, i: usize) {
        let r = self.rng.f32();
        let pet = &self.pets[i];
        let (state, lo, hi) = match pet.state {
            State::Walk => {
                if r < 0.35 {
                    (State::Sit, 40, 140)
                } else if r < 0.55 {
                    (State::Stand, 12, 40)
                } else {
                    (State::Walk, 30, 120)
                }
            }
            State::Stand => {
                if r < 0.7 {
                    (State::Walk, 30, 120)
                } else {
                    (State::Sit, 40, 140)
                }
            }
            State::Sit => {
                if r < 0.35 {
                    (State::Sleep, 120, 400)
                } else {
                    (State::Walk, 30, 120)
                }
            }
            State::Sleep => {
                if r < 0.6 {
                    (State::Walk, 30, 120)
                } else {
                    (State::Sit, 40, 100)
                }
            }
            State::Happy | State::Run => (State::Walk, 30, 100),
        };
        let pet = &mut self.pets[i];
        if state == State::Walk && pet.state != State::Walk || r > 0.8 {
            // Starting a stroll (or just changing its mind): maybe turn around.
            if self.rng.chance(0.5) {
                pet.facing_left = !pet.facing_left;
            }
        }
        pet.state = state;
        pet.timer = self.rng.range(lo, hi);
    }

    fn hearts(&mut self, x: f32, y: f32) {
        for k in 0..4 {
            self.particles.push(Particle {
                x: x + (k as f32 - 1.5) * 2.0,
                y: y - k as f32 * 0.5,
                vx: (self.rng.f32() - 0.5) * 0.2,
                vy: -0.15,
                ch: '♥',
                color: Color::AnsiValue(if k % 2 == 0 { 196 } else { 211 }),
                ttl: 22,
            });
        }
    }

    fn make_happy(&mut self, i: usize) {
        let (_, top, _, _) = self.bbox(&self.pets[i]);
        let x = self.pets[i].x;
        let pet = &mut self.pets[i];
        pet.state = State::Happy;
        pet.timer = 30;
        pet.label_ttl = 40;
        pet.chasing = false;
        self.hearts(x, top as f32 - 1.0);
    }

    fn update(&mut self) {
        self.tick += 1;
        let floor = self.floor() as f32;
        let w = self.w as f32;

        // Ball physics.
        let mut ball_gone = false;
        if let Some(b) = &mut self.ball {
            b.vy += 0.3;
            b.x += b.vx;
            b.y += b.vy;
            if b.y >= floor {
                b.y = floor;
                b.vy = if b.vy.abs() < 0.8 { 0.0 } else { -b.vy * 0.6 };
                b.vx *= 0.9;
            }
            if b.x < 0.0 {
                b.x = 0.0;
                b.vx = -b.vx * 0.8;
            }
            if b.x > w - 1.0 {
                b.x = w - 1.0;
                b.vx = -b.vx * 0.8;
            }
            b.ttl = b.ttl.saturating_sub(1);
            ball_gone = b.ttl == 0;
        }
        if ball_gone {
            self.ball = None;
        }

        let mut caught = None;
        for i in 0..self.pets.len() {
            let half = self.bbox(&self.pets[i]).2 as f32 / 2.0;
            let ball = self.ball.as_ref().map(|b| (b.x, b.y));
            let pet = &mut self.pets[i];
            pet.anim = pet.anim.wrapping_add(1);
            pet.label_ttl = pet.label_ttl.saturating_sub(1);
            let speed = pet.species().walk_speed();

            match (ball, pet.chasing) {
                (Some((bx, by)), true) => {
                    pet.state = State::Run;
                    let dx = bx - pet.x;
                    pet.facing_left = dx < 0.0;
                    // The ball is caught by the pet's mouth, near the front.
                    let mouth = pet.x + if pet.facing_left { -half + 1.0 } else { half - 1.0 };
                    if (bx - mouth).abs() < 1.5 && by >= floor - 3.0 && caught.is_none() {
                        caught = Some(i);
                    } else {
                        let step = (speed * 3.0).min(dx.abs());
                        pet.x += step * dx.signum();
                    }
                    continue;
                }
                (None, true) => {
                    pet.chasing = false;
                    pet.state = State::Stand;
                    pet.timer = 10;
                }
                _ => {}
            }

            if pet.state == State::Walk {
                pet.x += if pet.facing_left { -speed } else { speed };
                if pet.x - half < 0.0 {
                    pet.x = half;
                    pet.facing_left = false;
                } else if pet.x + half > w {
                    pet.x = w - half;
                    pet.facing_left = true;
                }
            }
            pet.x = pet.x.clamp(half.min(w / 2.0), (w - half).max(w / 2.0));

            if pet.timer > 0 {
                pet.timer -= 1;
            } else {
                self.next_state(i);
            }

            // Little z's float up from sleeping pets.
            let pet = &self.pets[i];
            if pet.state == State::Sleep && (self.tick + pet.seed % 16) % 16 == 0 {
                let (_, top, _, _) = self.bbox(pet);
                let dir = if pet.facing_left { -1.0 } else { 1.0 };
                let big = (self.tick / 16) % 2 == 0;
                self.particles.push(Particle {
                    x: pet.x + dir * (half - 3.0),
                    y: top as f32 - 0.5,
                    vx: dir * 0.06,
                    vy: -0.12,
                    ch: if big { 'Z' } else { 'z' },
                    color: Color::AnsiValue(153),
                    ttl: 28,
                });
            }
        }

        if let Some(i) = caught {
            self.ball = None;
            for p in self.pets.iter_mut() {
                if p.chasing {
                    p.chasing = false;
                    p.state = State::Stand;
                    p.timer = 15;
                }
            }
            self.make_happy(i);
        }

        for p in self.particles.iter_mut() {
            p.x += p.vx;
            p.y += p.vy;
            p.ttl = p.ttl.saturating_sub(1);
        }
        self.particles.retain(|p| p.ttl > 0 && p.y >= 0.0);
    }

    fn pet_at(&self, x: i32, y: i32) -> Option<usize> {
        // Front-most pet first.
        let mut order: Vec<usize> = (0..self.pets.len()).collect();
        order.sort_by_key(|&i| self.pets[i].lane);
        order.into_iter().find(|&i| {
            let (ox, oy, w, h) = self.bbox(&self.pets[i]);
            x >= ox && x < ox + w && y >= oy && y < oy + h
        })
    }

    fn render(&mut self, out: &mut impl Write) -> io::Result<()> {
        let mut g = Grid::new(self.w, self.h);

        if self.w < 24 || self.h < 8 {
            g.text(0, 0, "terminal too small for pets :(", Color::AnsiValue(244));
            return self.flush(g, out);
        }

        // Pets, back lanes first.
        let mut order: Vec<usize> = (0..self.pets.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(self.pets[i].lane));

        if self.style == Style::Pixel {
            self.draw_pixels(&mut g, &order);
        }

        // Ground.
        let ground_y = self.h as i32 - 1;
        for x in 0..self.w as i32 {
            g.put(x, ground_y, '▔', Color::AnsiValue(240));
        }

        for &i in order.iter().filter(|_| self.style == Style::Ascii) {
            let pet = &self.pets[i];
            let s = self.sprite_for(pet);
            let (ox, oy, _, _) = self.bbox(pet);
            for (r, row) in s.cells.iter().enumerate() {
                for (c, cell) in row.iter().enumerate() {
                    if let Some(ch) = *cell {
                        let fg = pet.variant.color_at(ch, r, c, s.h, pet.seed);
                        g.put(ox + c as i32, oy + r as i32, ch, fg);
                    }
                }
            }
        }

        // Name tags.
        for &i in &order {
            let pet = &self.pets[i];
            if self.show_names || pet.label_ttl > 0 {
                let (_, oy, _, _) = self.bbox(pet);
                let label = &pet.name;
                let lx = pet.x.round() as i32 - label.chars().count() as i32 / 2;
                g.text(lx, oy - 1, label, pet.variant.main_color());
            }
        }

        if let Some(b) = &self.ball {
            g.put(b.x.round() as i32, b.y.round() as i32, '●', Color::AnsiValue(196));
        }

        for p in &self.particles {
            g.put(p.x.round() as i32, p.y.round() as i32, p.ch, p.color);
        }

        if self.show_help {
            let txt: String = HELP.chars().take(self.w as usize).collect();
            g.text(0, 0, &txt, Color::AnsiValue(244));
            if self.pets.is_empty() {
                let msg = "no pets yet: press c, d or a to spawn one";
                g.text((self.w as i32 - msg.len() as i32) / 2, self.h as i32 / 2, msg, Color::AnsiValue(250));
            }
        }

        self.flush(g, out)
    }

    /// Paint pixel-art pets into the grid, two pixels per cell.
    fn draw_pixels(&self, g: &mut Grid, order: &[usize]) {
        let (w, h) = (g.w as usize, g.h as usize * 2);
        let mut px: Vec<Option<Color>> = vec![None; w * h];
        for &i in order {
            let pet = &self.pets[i];
            let s = self.pix.get(pet.species(), pet.facing_left, self.pose_for(pet));
            let (ox, oy, _, _) = self.bbox(pet);
            let py0 = oy * 2;
            for y in 0..s.h {
                for x in 0..s.w {
                    let (sx, sy) = (ox + x as i32, py0 + y as i32);
                    if sx < 0 || sy < 0 || sx as usize >= w || sy as usize >= h {
                        continue;
                    }
                    if let Some(c) = s.color(pet.variant, x, y, pet.seed) {
                        px[sy as usize * w + sx as usize] = Some(c);
                    }
                }
            }
        }
        for row in 0..g.h as usize {
            for x in 0..w {
                let top = px[row * 2 * w + x];
                let bot = px[(row * 2 + 1) * w + x];
                let cell = match (top, bot) {
                    (None, None) => continue,
                    (Some(t), None) => Cell { ch: '▀', fg: t, bg: Color::Reset },
                    (None, Some(b)) => Cell { ch: '▄', fg: b, bg: Color::Reset },
                    (Some(t), Some(b)) if t == b => Cell { ch: '█', fg: t, bg: Color::Reset },
                    (Some(t), Some(b)) => Cell { ch: '▀', fg: t, bg: b },
                };
                g.cells[row * w + x] = cell;
            }
        }
    }

    /// Draw only the cells that changed since the last frame.
    fn flush(&mut self, g: Grid, out: &mut impl Write) -> io::Result<()> {
        let full = match &self.prev {
            Some(p) => p.w != g.w || p.h != g.h,
            None => true,
        };
        if full {
            queue!(out, ResetColor, terminal::Clear(terminal::ClearType::All))?;
        }
        let mut last_fg = None;
        let mut last_bg = None;
        for y in 0..g.h {
            let mut cursor_ok = false;
            for x in 0..g.w {
                let idx = y as usize * g.w as usize + x as usize;
                let cell = g.cells[idx];
                let changed = full || self.prev.as_ref().map(|p| p.cells[idx] != cell).unwrap_or(true);
                if !changed {
                    cursor_ok = false;
                    continue;
                }
                if !cursor_ok {
                    queue!(out, cursor::MoveTo(x, y))?;
                    cursor_ok = true;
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
            }
        }
        out.flush()?;
        self.prev = Some(g);
        Ok(())
    }

    /// Returns false when the user wants to quit.
    fn handle(&mut self, ev: Event) -> bool {
        match ev {
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                match k.code {
                    KeyCode::Char('q') | KeyCode::Esc => return false,
                    KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => return false,
                    KeyCode::Char('c') => self.spawn_random_of(Species::Cat),
                    KeyCode::Char('d') => self.spawn_random_of(Species::Dog),
                    KeyCode::Char('a') => self.spawn_random_of(Species::Axolotl),
                    KeyCode::Char('r') => {
                        let v = self.rng.pick(VARIANTS);
                        self.spawn(v, None);
                    }
                    KeyCode::Char('b') | KeyCode::Char(' ') => self.throw_ball(None, None),
                    KeyCode::Char('x') | KeyCode::Backspace => {
                        self.pets.pop();
                    }
                    KeyCode::Char('n') => self.show_names = !self.show_names,
                    KeyCode::Char('s') => {
                        self.style = match self.style {
                            Style::Pixel => Style::Ascii,
                            Style::Ascii => Style::Pixel,
                        };
                    }
                    KeyCode::Char('h') | KeyCode::Char('?') => self.show_help = !self.show_help,
                    _ => {}
                }
            }
            Event::Mouse(m) if m.kind == MouseEventKind::Down(MouseButton::Left) => {
                let (x, y) = (m.column as i32, m.row as i32);
                match self.pet_at(x, y) {
                    Some(i) => self.make_happy(i),
                    None => {
                        self.throw_ball(Some(x as f32), Some(y as f32));
                    }
                }
            }
            Event::Resize(w, h) => {
                self.w = w;
                self.h = h;
                self.prev = None;
            }
            _ => {}
        }
        true
    }

    pub fn run(mut self) -> io::Result<()> {
        let mut out = io::stdout();
        terminal::enable_raw_mode()?;
        execute!(out, EnterAlternateScreen, cursor::Hide, EnableMouseCapture)?;

        // Make sure the terminal is restored even if something panics.
        let default_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            restore();
            default_hook(info);
        }));

        let result = (|| -> io::Result<()> {
            let mut next = Instant::now();
            loop {
                let now = Instant::now();
                let timeout = next.saturating_duration_since(now);
                if event::poll(timeout)? {
                    if !self.handle(event::read()?) {
                        return Ok(());
                    }
                    continue;
                }
                next += TICK;
                if next < Instant::now() {
                    next = Instant::now() + TICK;
                }
                self.update();
                self.render(&mut out)?;
            }
        })();

        restore();
        result
    }
}

fn restore() {
    let mut out = io::stdout();
    let _ = execute!(out, ResetColor, DisableMouseCapture, cursor::Show, LeaveAlternateScreen);
    let _ = terminal::disable_raw_mode();
}

/// Render one sprite as coloured text (used by `pet list`).
pub fn sprite_lines(variant: &Variant, pose: Pose, color: bool) -> Vec<String> {
    let bank = Bank::new();
    let s = bank.get(variant.species, false, pose);
    s.cells
        .iter()
        .enumerate()
        .map(|(r, row)| {
            let mut line = String::new();
            for (c, cell) in row.iter().enumerate() {
                let ch = cell.unwrap_or(' ');
                if color && ch != ' ' {
                    if let Color::AnsiValue(n) = variant.color_at(ch, r, c, s.h, 7) {
                        line.push_str(&format!("\x1b[38;5;{n}m{ch}\x1b[0m"));
                        continue;
                    }
                }
                line.push(ch);
            }
            line
        })
        .collect()
}
