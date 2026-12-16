//! The playground: world simulation, rendering and the event loop.

use std::io;
use std::time::{Duration, Instant};

use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers,
    MouseButton, MouseEventKind,
};
use crossterm::style::{Color, ResetColor};
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::{cursor, execute};

use crate::pet::{variants_of, Pet, Species, State, Variant, VARIANTS};
use crate::pixel::{to_color, PixBank};
use crate::rng::Rng;
use crate::screen::{Cell, Grid, Screen};
use crate::sprites::{Bank, Pose, Sprite};

const TICK: Duration = Duration::from_millis(80);
const HELP: &str = " pet · [c]at [d]og [a]xolotl [b]all [y]arn [x] remove [s]tyle [h]ide help [q]uit · click a pet to pet it ";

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

/// A ball of yarn that cats bat around.
pub struct Yarn {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    /// Ticks until it's tidied away once nobody plays with it.
    ttl: u32,
    /// Distance rolled, for the rolling animation.
    roll: f32,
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

pub struct App {
    w: u16,
    h: u16,
    pets: Vec<Pet>,
    ball: Option<Ball>,
    yarn: Option<Yarn>,
    particles: Vec<Particle>,
    rng: Rng,
    bank: Bank,
    pix: PixBank,
    style: Style,
    show_help: bool,
    tick: u64,
    /// Number of depth rows pets can walk on.
    lanes: u16,
    /// Living in a strip under a shell (`pet shell`) rather than full screen.
    embedded: bool,
}

impl App {
    pub fn new(requests: &[&'static Variant], style: Style, w: u16, h: u16, embedded: bool) -> Self {
        let mut app = App {
            w,
            h,
            pets: Vec::new(),
            ball: None,
            yarn: None,
            particles: Vec::new(),
            rng: Rng::new(),
            bank: Bank::new(),
            pix: PixBank::new(),
            style,
            show_help: !embedded,
            tick: 0,
            lanes: if embedded { 1 } else { 3 },
            embedded,
        };
        for variant in requests {
            app.spawn(variant);
        }
        app
    }

    pub fn resize(&mut self, w: u16, h: u16) {
        self.w = w;
        self.h = h;
    }

    pub fn remove_newest(&mut self) {
        self.pets.pop();
    }

    pub fn clear(&mut self) {
        self.pets.clear();
        self.ball = None;
        self.yarn = None;
    }

    pub fn toggle_style(&mut self) {
        self.style = match self.style {
            Style::Pixel => Style::Ascii,
            Style::Ascii => Style::Pixel,
        };
    }

    /// Roll a ball of yarn in and send the nearest awake cat to play with it.
    pub fn yarn(&mut self) {
        let x = 4.0 + self.rng.f32() * (self.w as f32 - 8.0);
        let cat = (0..self.pets.len())
            .filter(|&i| self.pets[i].species() == Species::Cat && self.pets[i].state != State::Sleep)
            .min_by_key(|&i| (self.pets[i].x - x).abs() as i32);
        self.drop_yarn(x);
        if let Some(i) = cat {
            self.start_play(i);
        }
    }

    fn drop_yarn(&mut self, x: f32) {
        let top = if self.embedded { 0.0 } else { 2.0 };
        let vx = (self.rng.f32() - 0.5) * 1.2;
        self.yarn = Some(Yarn { x, y: top, vx, vy: 0.0, ttl: 600, roll: 0.0 });
    }

    fn start_play(&mut self, i: usize) {
        let pet = &mut self.pets[i];
        pet.state = State::Play;
        pet.lane = 0; // the yarn rolls along the front row
        pet.timer = 400;
        pet.bats = 0;
        pet.swipe = 0;
    }

    pub fn ball(&mut self) {
        self.throw_ball(None, None);
    }

    fn floor(&self) -> i32 {
        self.h as i32 - 2
    }

    pub fn spawn(&mut self, variant: &'static Variant) {
        // Try a few random spots and keep the one furthest from other pets
        // in the same lane, so new arrivals don't pile on top of each other.
        let margin = 10.0;
        let span = (self.w as f32 - 2.0 * margin).max(1.0);
        let mut best = (f32::MIN, 0.0, 0u16);
        for _ in 0..12 {
            let x = margin + self.rng.f32() * span;
            let lane = self.rng.range(0, self.lanes as u32 - 1) as u16;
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
            x: best.1,
            lane: best.2,
            facing_left: self.rng.chance(0.5),
            state: State::Walk,
            timer: self.rng.range(20, 80),
            anim: self.rng.range(0, 100),
            chasing: false,
            swipe: 0,
            bats: 0,
            seed: self.rng.next_u64(),
        };
        self.pets.push(pet);
    }

    pub fn spawn_random_of(&mut self, species: Species) {
        let vs: Vec<_> = variants_of(species).collect();
        let v = *self.rng.pick(&vs);
        self.spawn(v);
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
                const CYCLE: [Pose; 4] = [Pose::Walk0, Pose::Walk1, Pose::Walk2, Pose::Walk3];
                CYCLE[((pet.x / 1.2).floor() as i64).rem_euclid(4) as usize]
            }
            State::Stand => Pose::Walk0,
            State::Happy => Pose::Happy,
            State::Stretch => Pose::Stretch,
            State::Scratch => {
                if (pet.anim / 3) % 2 == 0 {
                    Pose::Scratch0
                } else {
                    Pose::Scratch1
                }
            }
            State::Play => {
                if pet.swipe > 0 {
                    Pose::Play1
                } else if self.yarn.as_ref().map(|y| (y.x - pet.x).abs() > 9.0).unwrap_or(false) {
                    // Trotting after the yarn.
                    const CYCLE: [Pose; 4] = [Pose::Walk0, Pose::Walk1, Pose::Walk2, Pose::Walk3];
                    CYCLE[((pet.x / 1.2).floor() as i64).rem_euclid(4) as usize]
                } else {
                    Pose::Play0
                }
            }
            State::Sit => {
                let t = pet.anim;
                if t % 45 < 3 {
                    return Pose::Blink;
                }
                // Dogs wag all the time, cats flick their tail now and then,
                // axolotls wiggle their gills slowly.
                let moved = match pet.species() {
                    Species::Dog => (t / 3) % 2 == 0,
                    Species::Cat => (t / 40) % 3 == 0 && (t / 5) % 2 == 0,
                    Species::Axolotl => (t / 8) % 2 == 0,
                };
                if moved {
                    Pose::Sit2
                } else {
                    Pose::Sit
                }
            }
            State::Sleep => {
                if (pet.anim / 18) % 2 == 0 {
                    Pose::Sleep
                } else {
                    Pose::Sleep2
                }
            }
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
        // Happy pets hop.
        let hop = (pet.state == State::Happy && (pet.anim / 3) % 2 == 0) as i32;
        let bottom = self.floor() - pet.lane as i32 - hop;
        (pet.x.round() as i32 - w as i32 / 2, bottom - h as i32 + 1, w as i32, h as i32)
    }

    fn next_state(&mut self, i: usize) {
        let r = self.rng.f32();
        let pet = &self.pets[i];
        let (state, lo, hi) = match pet.state {
            State::Walk => {
                if r < 0.3 {
                    (State::Sit, 40, 140)
                } else if r < 0.48 {
                    (State::Stand, 12, 40)
                } else if r < 0.56 {
                    (State::Stretch, 22, 30)
                } else if r < 0.64 && pet.species() == Species::Cat && self.yarn.is_none() {
                    (State::Play, 400, 400)
                } else {
                    (State::Walk, 30, 120)
                }
            }
            State::Stand => {
                if r < 0.6 {
                    (State::Walk, 30, 120)
                } else if r < 0.7 {
                    (State::Stretch, 22, 30)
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
                // Waking up: usually with a good stretch.
                if r < 0.6 {
                    (State::Stretch, 22, 30)
                } else if r < 0.8 {
                    (State::Walk, 30, 120)
                } else {
                    (State::Sit, 40, 100)
                }
            }
            State::Stretch | State::Happy | State::Run => (State::Walk, 30, 100),
            State::Scratch => (State::Walk, 30, 100),
            State::Play => (State::Sit, 40, 120),
        };
        if state == State::Play {
            // A cat decided to play: roll some yarn out in front of it.
            let dir = if pet.facing_left { -1.0 } else { 1.0 };
            let x = (pet.x + dir * 12.0).clamp(3.0, self.w as f32 - 3.0);
            self.drop_yarn(x);
            self.start_play(i);
            return;
        }
        if self.pets[i].state == State::Scratch {
            // Done scratching: walk away from the wall.
            let pet = &mut self.pets[i];
            pet.facing_left = !pet.facing_left;
            pet.state = State::Walk;
            pet.timer = self.rng.range(30, 100);
            return;
        }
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

    pub fn make_happy(&mut self, i: usize) {
        let (_, top, _, _) = self.bbox(&self.pets[i]);
        let x = self.pets[i].x;
        let pet = &mut self.pets[i];
        pet.state = State::Happy;
        pet.timer = 30;
        pet.chasing = false;
        self.hearts(x, top as f32 - 1.0);
    }

    pub fn update(&mut self) {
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

        // Yarn physics: rolls, bounces a little, and slows down.
        let mut yarn_gone = false;
        if let Some(y) = &mut self.yarn {
            y.vy += 0.3;
            y.x += y.vx;
            y.y += y.vy;
            y.roll += y.vx.abs();
            if y.y >= floor {
                y.y = floor;
                y.vy = if y.vy.abs() < 0.8 { 0.0 } else { -y.vy * 0.4 };
                y.vx *= 0.88;
                if y.vx.abs() < 0.05 {
                    y.vx = 0.0;
                }
            }
            if y.x < 2.0 {
                y.x = 2.0;
                y.vx = -y.vx * 0.6;
            }
            if y.x > w - 3.0 {
                y.x = w - 3.0;
                y.vx = -y.vx * 0.6;
            }
            let played = self.pets.iter().any(|p| p.state == State::Play);
            if !played {
                y.ttl = y.ttl.saturating_sub(4);
            }
            yarn_gone = y.ttl == 0;
        }
        if yarn_gone {
            self.yarn = None;
        }

        let mut caught = None;
        for i in 0..self.pets.len() {
            let half = self.bbox(&self.pets[i]).2 as f32 / 2.0;
            let ball = self.ball.as_ref().map(|b| (b.x, b.y));
            let pet = &mut self.pets[i];
            pet.anim = pet.anim.wrapping_add(1);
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

            if pet.state == State::Play {
                match &mut self.yarn {
                    None => {
                        pet.state = State::Stand;
                        pet.timer = 10;
                    }
                    Some(y) => {
                        pet.swipe = pet.swipe.saturating_sub(1);
                        let dx = y.x - pet.x;
                        if pet.swipe == 0 {
                            pet.facing_left = dx < 0.0;
                        }
                        let dir = if pet.facing_left { -1.0 } else { 1.0 };
                        // Where the front paw lands.
                        let paw = pet.x + dir * (half - 1.0);
                        let gap = (y.x - paw) * dir;
                        let resting = y.vx.abs() < 0.4 && y.y >= floor - 0.5;
                        if gap > 1.5 || gap < -half {
                            // Trot after it.
                            let step = (speed * 1.8).min(gap.abs());
                            pet.x += step * dx.signum();
                        } else if pet.swipe == 0 && resting && pet.anim % 6 == 0 {
                            // Wind up... and bat it!
                            pet.swipe = 4;
                            pet.bats += 1;
                            let far = self.rng.chance(0.3);
                            y.vx = dir * (0.6 + self.rng.f32() * if far { 1.8 } else { 0.8 });
                            y.vy = -(0.4 + self.rng.f32() * 1.2);
                        }
                        if pet.bats >= 6 && pet.swipe == 0 {
                            pet.timer = 0; // had enough fun
                        }
                    }
                }
            }

            if pet.state == State::Scratch {
                // Stay pressed against the wall.
                pet.x = if pet.facing_left { half } else { w - half };
            }

            if pet.state == State::Walk {
                pet.x += if pet.facing_left { -speed } else { speed };
                let at_left = pet.x - half < 0.0;
                let at_right = pet.x + half > w;
                if at_left || at_right {
                    pet.x = if at_left { half } else { w - half };
                    if pet.species() == Species::Cat && self.rng.chance(0.5) {
                        // Reached the edge of the screen: sharpen those claws.
                        pet.facing_left = at_left;
                        pet.state = State::Scratch;
                        pet.timer = self.rng.range(35, 60);
                    } else {
                        pet.facing_left = at_right;
                    }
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

        // Scratch marks on the edge of the screen.
        for i in 0..self.pets.len() {
            let pet = &self.pets[i];
            if pet.state == State::Scratch && pet.anim % 6 == 0 {
                let (_, top, _, _) = self.bbox(pet);
                let x = if pet.facing_left { 0.0 } else { w - 1.0 };
                let y = top as f32 + self.rng.range(0, 3) as f32;
                self.particles.push(Particle {
                    x,
                    y,
                    vx: 0.0,
                    vy: 0.0,
                    ch: if pet.facing_left { '\\' } else { '/' },
                    color: Color::AnsiValue(180),
                    ttl: 70,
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

    pub fn pet_at(&self, x: i32, y: i32) -> Option<usize> {
        // Front-most pet first.
        let mut order: Vec<usize> = (0..self.pets.len()).collect();
        order.sort_by_key(|&i| self.pets[i].lane);
        order.into_iter().find(|&i| {
            let (ox, oy, w, h) = self.bbox(&self.pets[i]);
            x >= ox && x < ox + w && y >= oy && y < oy + h
        })
    }

    /// Draw the playground into a fresh grid of the app's size.
    pub fn draw(&self) -> Grid {
        let mut g = Grid::new(self.w, self.h);

        let min_h = if self.embedded { 4 } else { 8 };
        if self.w < 24 || self.h < min_h {
            g.text(0, 0, "terminal too small for pets :(", Color::AnsiValue(244));
            return g;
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

        if let Some(b) = &self.ball {
            g.put(b.x.round() as i32, b.y.round() as i32, '●', Color::AnsiValue(196));
        }
        if let (Some(y), Style::Ascii) = (&self.yarn, self.style) {
            g.put(y.x.round() as i32, y.y.round() as i32, '@', Color::AnsiValue(168));
        }

        for p in &self.particles {
            g.put(p.x.round() as i32, p.y.round() as i32, p.ch, p.color);
        }

        if self.show_help {
            let txt: String = HELP.chars().take(self.w as usize).collect();
            g.text(0, 0, &txt, Color::AnsiValue(244));
        }
        if self.pets.is_empty() {
            let msg = if self.embedded {
                "no pets here yet: type `pet cat`, `pet dog` or `pet axolotl` to call one"
            } else {
                "no pets yet: press c, d or a to spawn one"
            };
            g.text((self.w as i32 - msg.len() as i32) / 2, self.h as i32 / 2, msg, Color::AnsiValue(244));
        }

        g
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
        if let Some(yarn) = &self.yarn {
            // A 4x4 ball of yarn with a loose bit of string trailing behind.
            const BALL: [&str; 4] = [".AA.", "ABAA", "AABA", ".AA."];
            const BALL2: [&str; 4] = [".AA.", "AABA", "ABAA", ".AA."];
            let art = if (yarn.roll as i64 / 2) % 2 == 0 { BALL } else { BALL2 };
            let (main, dark) = (to_color(0xd9506f), to_color(0x9e3350));
            let cx = yarn.x.round() as i32 - 2;
            let bottom = yarn.y.round() as i32 * 2 + 1;
            let mut put = |x: i32, y: i32, c: Color| {
                if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                    px[y as usize * w + x as usize] = Some(c);
                }
            };
            for (r, line) in art.iter().enumerate() {
                for (c, ch) in line.chars().enumerate() {
                    let col = match ch {
                        'A' => main,
                        'B' => dark,
                        _ => continue,
                    };
                    put(cx + c as i32, bottom - 3 + r as i32, col);
                }
            }
            let back = if yarn.vx > 0.0 { -1 } else { 4 };
            let step = if yarn.vx > 0.0 { -1 } else { 1 };
            for k in 0..3 {
                put(cx + back + k * step, bottom - (k % 2), main);
            }
        }
        for row in 0..g.h as usize {
            for x in 0..w {
                let top = px[row * 2 * w + x];
                let bot = px[(row * 2 + 1) * w + x];
                let cell = match (top, bot) {
                    (None, None) => continue,
                    (Some(t), None) => Cell::plain('▀', t, Color::Reset),
                    (None, Some(b)) => Cell::plain('▄', b, Color::Reset),
                    (Some(t), Some(b)) if t == b => Cell::plain('█', t, Color::Reset),
                    (Some(t), Some(b)) => Cell::plain('▀', t, b),
                };
                g.cells[row * w + x] = cell;
            }
        }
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
                        self.spawn(v);
                    }
                    KeyCode::Char('b') | KeyCode::Char(' ') => self.throw_ball(None, None),
                    KeyCode::Char('y') => self.yarn(),
                    KeyCode::Char('x') | KeyCode::Backspace => {
                        self.pets.pop();
                    }
                    KeyCode::Char('s') => self.toggle_style(),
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
            Event::Resize(w, h) => self.resize(w, h),
            _ => {}
        }
        true
    }

    /// Run full screen until the user quits.
    pub fn run(mut self) -> io::Result<()> {
        let mut out = io::stdout();
        let mut screen = Screen::default();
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
                screen.flush(self.draw(), None, &mut out)?;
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
