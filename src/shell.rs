//! `pet shell`: run your normal shell with the pets living in a strip at the
//! bottom of the window.
//!
//! The shell runs in a pseudo-terminal. Its output is fed to a terminal
//! emulator (the `vt100` crate) and we draw that emulator's screen in the top
//! part of the window and the pets underneath, the same way tmux does.
//!
//! Inside the shell the `PET_SHELL` environment variable points at a small
//! command file. Running `pet cat`, `pet ball` etc. appends a line to it,
//! which this host reads and acts on.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::num::NonZeroU16;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crossterm::style::Color;
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::{cursor, execute};
use portable_pty::{native_pty_system, CommandBuilder, PtySize};

use crate::app::{App, Style};
use crate::pet::{find_variant, Species, Variant};
use crate::screen::{Cell, Grid, Screen, BOLD, DIM, INVERSE, ITALIC, UNDERLINE};

pub const ENV: &str = "PET_SHELL";
const TICK: Duration = Duration::from_millis(80);
const SCROLLBACK: usize = 5000;

enum Msg {
    Input(Vec<u8>),
    Output(Vec<u8>),
    Exited,
}

/// Collects things the emulated terminal wants to say back.
#[derive(Default)]
struct Replies {
    /// Answers to queries (cursor position, device attributes) for the shell.
    to_shell: Vec<u8>,
    /// Bells and window titles, passed on to the real terminal.
    to_host: Vec<u8>,
}

impl vt100::Callbacks for Replies {
    fn audible_bell(&mut self, _: &mut vt100::Screen) {
        self.to_host.push(0x07);
    }

    fn set_window_title(&mut self, _: &mut vt100::Screen, title: &[u8]) {
        self.to_host.extend_from_slice(b"\x1b]2;");
        self.to_host.extend_from_slice(title);
        self.to_host.push(0x07);
    }

    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        i1: Option<u8>,
        _i2: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        let first = params.first().and_then(|p| p.first()).copied().unwrap_or(0);
        match (i1, c, first) {
            // Device status report: "are you OK?"
            (None, 'n', 5) => self.to_shell.extend_from_slice(b"\x1b[0n"),
            // Cursor position report.
            (None, 'n', 6) => {
                let (row, col) = screen.cursor_position();
                self.to_shell.extend_from_slice(format!("\x1b[{};{}R", row + 1, col + 1).as_bytes());
            }
            // Primary device attributes: claim to be a VT220-ish terminal.
            (None, 'c', 0) => self.to_shell.extend_from_slice(b"\x1b[?62;22c"),
            // Secondary device attributes.
            (Some(b'>'), 'c', 0) => self.to_shell.extend_from_slice(b"\x1b[>1;10;0c"),
            _ => {}
        }
    }
}

/// Lines appended to the command file by `pet` running inside the shell.
pub enum Command {
    Spawn { species: Species, variant: &'static str },
    Ball,
    Yarn,
    Remove,
    Clear,
    Style,
}

impl Command {
    fn encode(&self) -> String {
        match self {
            Command::Spawn { species, variant } => format!("spawn {} {}", species.name(), variant),
            Command::Ball => "ball".into(),
            Command::Yarn => "yarn".into(),
            Command::Remove => "remove".into(),
            Command::Clear => "clear".into(),
            Command::Style => "style".into(),
        }
    }

    fn apply(line: &str, app: &mut App) {
        let mut parts = line.splitn(4, ' ');
        match parts.next() {
            Some("spawn") => {
                let species = parts.next().and_then(Species::parse);
                let key = parts.next();
                if let (Some(species), Some(key)) = (species, key) {
                    if let Some(v) = find_variant(species, key) {
                        app.spawn(v);
                    }
                }
            }
            Some("ball") => app.ball(),
            Some("yarn") => app.yarn(),
            Some("remove") => app.remove_newest(),
            Some("clear") => app.clear(),
            Some("style") => app.toggle_style(),
            _ => {}
        }
    }
}

/// If we are inside a `pet shell`, the path of its command file.
pub fn host_file() -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os(ENV)?);
    p.exists().then_some(p)
}

/// Send commands to the `pet shell` we are running inside.
pub fn send(path: &Path, commands: &[Command]) -> Result<(), String> {
    let mut f = OpenOptions::new()
        .append(true)
        .open(path)
        .map_err(|e| format!("could not reach the pet shell: {e}"))?;
    let mut buf = String::new();
    for c in commands {
        buf.push_str(&c.encode());
        buf.push('\n');
    }
    // One write, so lines from two `pet` commands never interleave.
    f.write_all(buf.as_bytes()).map_err(|e| e.to_string())
}

/// Reads new lines from the command file as they are appended.
struct Inbox {
    path: PathBuf,
    offset: u64,
    partial: String,
}

impl Inbox {
    fn poll(&mut self) -> Vec<String> {
        let Ok(mut f) = File::open(&self.path) else { return Vec::new() };
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        if len <= self.offset {
            return Vec::new();
        }
        let mut buf = String::new();
        if f.seek(SeekFrom::Start(self.offset)).is_err() || f.read_to_string(&mut buf).is_err() {
            return Vec::new();
        }
        self.offset += buf.len() as u64;
        self.partial.push_str(&buf);
        let mut lines = Vec::new();
        while let Some(i) = self.partial.find('\n') {
            lines.push(self.partial[..i].to_string());
            self.partial.drain(..=i);
        }
        lines
    }
}

fn nz(n: u16) -> NonZeroU16 {
    NonZeroU16::new(n.max(1)).unwrap()
}

fn convert(c: vt100::Color) -> Color {
    match c {
        vt100::Color::Default => Color::Reset,
        vt100::Color::Idx(n) => Color::AnsiValue(n),
        vt100::Color::Rgb(r, g, b) => Color::Rgb { r, g, b },
    }
}

/// Copy the emulated shell screen into a grid.
fn shell_grid(screen: &vt100::Screen, w: u16, h: u16) -> Grid {
    let mut g = Grid::new(w, h);
    for row in 0..h {
        for col in 0..w {
            let Some(c) = screen.cell(row, col) else { continue };
            let contents = c.contents();
            let mut chars = contents.chars();
            let ch = chars.next().unwrap_or(' ');
            let rest: String = chars.collect();
            let mut attrs = 0;
            if c.bold() {
                attrs |= BOLD;
            }
            if c.dim() {
                attrs |= DIM;
            }
            if c.italic() {
                attrs |= ITALIC;
            }
            if c.underline() {
                attrs |= UNDERLINE;
            }
            if c.inverse() {
                attrs |= INVERSE;
            }
            g.cells[row as usize * w as usize + col as usize] = Cell {
                ch,
                extra: (!rest.is_empty()).then(|| rest.into_boxed_str()),
                wide_cont: c.is_wide_continuation(),
                fg: convert(c.fgcolor()),
                bg: convert(c.bgcolor()),
                attrs,
            };
        }
    }
    g
}

/// Turn the keyboard modes the shell asked for back off on exit.
const RESET_MODES: &str = "\x1b[?1l\x1b>\x1b[?2004l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1005l\x1b[?1006l";

fn restore() {
    let mut out = io::stdout();
    let _ = out.write_all(RESET_MODES.as_bytes());
    let _ = execute!(out, crossterm::style::ResetColor, cursor::Show, LeaveAlternateScreen);
    let _ = terminal::disable_raw_mode();
}

/// Scrollback keys: Shift+PageUp / Shift+PageDown.
const SCROLL_UP: &[u8] = b"\x1b[5;2~";
const SCROLL_DOWN: &[u8] = b"\x1b[6;2~";

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

pub fn run(requests: &[&'static Variant], style: Style, strip: u16) -> Result<i32, String> {
    if std::env::var_os(ENV).is_some() {
        return Err("you are already in a pet shell. Use `pet cat`, `pet dog` … to add pets here.".into());
    }
    let (mut w, mut h) = terminal::size().map_err(|e| e.to_string())?;
    if h < strip + 4 || w < 30 {
        return Err(format!(
            "the terminal is too small ({w}x{h}). It needs at least 30 columns and {} rows; try a smaller --height.",
            strip + 4
        ));
    }
    let shell_rows = |h: u16| h.saturating_sub(strip).max(1);

    // The command file other `pet` processes write to.
    let cmd_path = std::env::temp_dir().join(format!("pet-shell-{}.cmd", std::process::id()));
    File::create(&cmd_path).map_err(|e| format!("could not create {}: {e}", cmd_path.display()))?;
    let mut inbox = Inbox { path: cmd_path.clone(), offset: 0, partial: String::new() };

    // Start the user's shell in a pseudo-terminal.
    let pty = native_pty_system()
        .openpty(PtySize { rows: shell_rows(h), cols: w, pixel_width: 0, pixel_height: 0 })
        .map_err(|e| format!("could not open a pseudo-terminal: {e}"))?;
    // Start the shell the way a terminal app would on this system: macOS
    // terminals start login shells, Linux ones start ordinary interactive
    // shells (which read ~/.bashrc).
    let mut cmd = if cfg!(target_os = "macos") {
        CommandBuilder::new_default_prog()
    } else {
        CommandBuilder::new(std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/sh".into()))
    };
    if let Ok(cwd) = std::env::current_dir() {
        cmd.cwd(cwd);
    }
    cmd.env(ENV, &cmd_path);
    cmd.env("TERM", "xterm-256color");
    let mut child = pty.slave.spawn_command(cmd).map_err(|e| format!("could not start your shell: {e}"))?;
    drop(pty.slave);
    let mut reader = pty.master.try_clone_reader().map_err(|e| e.to_string())?;
    let mut writer = pty.master.take_writer().map_err(|e| e.to_string())?;

    let (tx, rx) = mpsc::channel();
    {
        let tx = tx.clone();
        thread::spawn(move || {
            let mut buf = [0u8; 16 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => {
                        let _ = tx.send(Msg::Exited);
                        break;
                    }
                    Ok(n) => {
                        if tx.send(Msg::Output(buf[..n].to_vec())).is_err() {
                            break;
                        }
                    }
                }
            }
        });
    }
    thread::spawn(move || {
        let mut stdin = io::stdin();
        let mut buf = [0u8; 4096];
        while let Ok(n) = stdin.read(&mut buf) {
            if n == 0 || tx.send(Msg::Input(buf[..n].to_vec())).is_err() {
                break;
            }
        }
    });

    terminal::enable_raw_mode().map_err(|e| e.to_string())?;
    let mut out = io::stdout();
    execute!(out, EnterAlternateScreen).map_err(|e| e.to_string())?;
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        default_hook(info);
    }));

    let mut parser = vt100::Parser::new_with_callbacks(nz(shell_rows(h)), nz(w), SCROLLBACK, Replies::default());
    let mut app = App::new(requests, style, w, strip, true);
    let mut screen = Screen::default();
    let mut modes = String::new();
    let mut scroll: usize = 0;
    let mut next_tick = Instant::now();

    let result = (|| -> io::Result<()> {
        loop {
            let timeout = next_tick.saturating_duration_since(Instant::now());
            let mut msgs = Vec::new();
            match rx.recv_timeout(timeout) {
                Ok(m) => msgs.push(m),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            }
            msgs.extend(rx.try_iter());

            for m in msgs {
                match m {
                    Msg::Output(bytes) => parser.process(&bytes),
                    Msg::Exited => return Ok(()),
                    Msg::Input(mut bytes) => {
                        // Shift+PageUp/Down scroll back through the shell's history.
                        let page = shell_rows(h) as usize / 2;
                        let mut scrolled = false;
                        while let Some(i) = find(&bytes, SCROLL_UP) {
                            scroll = (scroll + page).min(SCROLLBACK);
                            bytes.drain(i..i + SCROLL_UP.len());
                            scrolled = true;
                        }
                        while let Some(i) = find(&bytes, SCROLL_DOWN) {
                            scroll = scroll.saturating_sub(page);
                            bytes.drain(i..i + SCROLL_DOWN.len());
                            scrolled = true;
                        }
                        if !bytes.is_empty() {
                            scroll = 0; // typing jumps back to the bottom
                            writer.write_all(&bytes)?;
                            writer.flush()?;
                        }
                        if scrolled || !bytes.is_empty() {
                            parser.screen_mut().set_scrollback(scroll);
                            scroll = parser.screen().scrollback();
                        }
                    }
                }
            }

            // Answer terminal queries and forward bells / titles.
            let replies = std::mem::take(&mut parser.callbacks_mut().to_shell);
            if !replies.is_empty() {
                writer.write_all(&replies)?;
                writer.flush()?;
            }
            let host = std::mem::take(&mut parser.callbacks_mut().to_host);
            if !host.is_empty() {
                out.write_all(&host)?;
            }
            // Keep the real terminal's keyboard modes (arrow keys in vim,
            // bracketed paste, …) in step with what the shell asked for.
            let m = parser.screen().input_mode_formatted();
            if m != modes {
                out.write_all(m.as_bytes())?;
                modes = m;
            }

            if Instant::now() >= next_tick {
                next_tick = Instant::now() + TICK;
                let (nw, nh) = terminal::size()?;
                if (nw, nh) != (w, h) {
                    (w, h) = (nw, nh);
                    let _ = pty.master.resize(PtySize { rows: shell_rows(h), cols: w, pixel_width: 0, pixel_height: 0 });
                    parser.screen_mut().set_size(nz(shell_rows(h)), nz(w));
                    app.resize(w, strip);
                    screen.invalidate();
                }
                for line in inbox.poll() {
                    Command::apply(&line, &mut app);
                }
                app.update();
            }

            let rows = shell_rows(h);
            let vt = parser.screen();
            let mut g = Grid::new(w, h);
            g.blit(&shell_grid(vt, w, rows), 0);
            g.blit(&app.draw(), rows);
            if scroll > 0 {
                let msg = format!(" scrolled back {scroll} lines · Shift+PageDown or type to return ");
                let x = w.saturating_sub(msg.chars().count() as u16) as i32;
                g.text(x, 0, &msg, Color::AnsiValue(214));
            }
            let (crow, ccol) = vt.cursor_position();
            let cursor_at = (!vt.hide_cursor() && scroll == 0).then_some((ccol, crow));
            screen.flush(g, cursor_at, &mut out)?;
        }
    })();

    restore();
    let _ = fs::remove_file(&cmd_path);
    if result.is_err() {
        let _ = child.kill();
    }
    let code = child.wait().map(|s| s.exit_code() as i32).unwrap_or(0);
    result.map_err(|e| e.to_string())?;
    Ok(code)
}
