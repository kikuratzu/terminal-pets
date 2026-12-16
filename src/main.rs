//! `pet` — little pets that wander around your terminal.
//!
//!     pet                     a random pet
//!     pet cat                 a random cat
//!     pet cat calico          a specific cat
//!     pet dog corgi cat axolotl
//!     pet 3 dogs              three random dogs
//!     pet zoo                 one of every pet
//!     pet list                show every pet you can spawn

mod app;
mod autostart;
mod pet;
mod pixel;
mod rng;
mod screen;
#[cfg(unix)]
mod shell;
mod sprites;

use std::io::IsTerminal;
use std::process::{Command, ExitCode};

use pet::{find_variant, variants_of, Species, Variant, VARIANTS};
use rng::Rng;
use sprites::Pose;

type Request = &'static Variant;

const USAGE: &str = "\
pet - little pets that wander around your terminal

USAGE:
    pet shell [PETS...]                   keep using your terminal with the
                                          pets walking along the bottom
    pet [COUNT] <SPECIES> [VARIANT] ...   spawn pets (several allowed)
    pet                                   spawn a random pet
    pet zoo                               spawn one of every pet
    pet list                              show all pets and variants
    pet autostart [PETS...]               open every new terminal as a pet shell
    pet autostart off                     stop doing that
    pet help                              show this help

INSIDE `pet shell`:
    pet cat, pet dog corgi, pet zoo …     call more pets into the strip
    pet ball                              throw a ball
    pet yarn                              give the cats a ball of yarn
    pet bye                               send the newest pet away
    pet clear                             send all pets away
    pet style                             toggle pixel/ASCII art
    exit                                  leave (just like a normal shell)
    Shift+PageUp / Shift+PageDown         scroll back through the output

SPECIES:  cat, dog, axolotl   (plurals and 'axo' work too)

OPTIONS:
        --ascii           draw classic ASCII art instead of pixel art
    -H, --height <LINES>  height of the pet strip in `pet shell` (default 8)
    -p, --pane [LINES]    inside tmux: open the pets in a small pane at the
                          bottom of the window so you can keep working
    -V, --version         print the version

EXAMPLES:
    pet shell cat dog           work as usual, with a cat and a dog below
    pet cat                     a random cat
    pet cat calico              a calico cat
    pet dog corgi
    pet 3 cats dog axolotl
    pet zoo --pane

KEYS (while running):
    c / d / a   add a cat / dog / axolotl      r   add a random pet
    b, space    throw a ball                   x   remove the newest pet
    y           give the cats a ball of yarn
    s           switch pixel art / ASCII art   h   toggle the help bar
    mouse       click a pet to pet it, click anywhere else to drop a ball
    q, Esc      quit
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(args) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(code) => ExitCode::from(code.clamp(1, 255) as u8),
        Err(msg) => {
            eprintln!("pet: {msg}");
            ExitCode::FAILURE
        }
    }
}

/// Things you can ask a running `pet shell` to do besides adding pets.
#[derive(Clone, Copy, PartialEq)]
enum Action {
    Ball,
    Yarn,
    Bye,
    Clear,
    Style,
}

/// Returns the exit code.
fn run(args: Vec<String>) -> Result<i32, String> {
    let mut rng = Rng::new();
    let mut requests: Vec<Request> = Vec::new();
    let mut pane: Option<u16> = None;
    let mut style = app::Style::Pixel;
    let mut want_list = false;
    let mut want_shell = false;
    let mut strip: u16 = 8;
    let mut actions: Vec<Action> = Vec::new();
    let mut autostarted = false;
    let mut pending_count: Option<u32> = None;

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        let next = args.get(i + 1).map(|s| s.as_str());
        match arg {
            "help" | "-h" | "--help" => {
                print!("{USAGE}");
                return Ok(0);
            }
            "-V" | "--version" | "version" => {
                println!("pet {}", env!("CARGO_PKG_VERSION"));
                return Ok(0);
            }
            "list" | "ls" | "--list" => want_list = true,
            "sprites" => {
                // Undocumented: dump every pose, handy when editing the art.
                let color = std::io::stdout().is_terminal();
                for species in Species::ALL {
                    let v = variants_of(species).next().unwrap();
                    for pose in Pose::ALL {
                        println!("{} {}:", species.name(), pose.name());
                        let lines = if color {
                            pixel::sprite_lines(v, pose)
                        } else {
                            app::sprite_lines(v, pose, false)
                        };
                        for l in lines.into_iter().chain(app::sprite_lines(v, pose, color)) {
                            println!("  {l}");
                        }
                    }
                }
                return Ok(0);
            }
            "shell" | "sh" => want_shell = true,
            "autostart" => {
                let rest = &args[i + 1..];
                // Check the pets now rather than in every new terminal.
                let pets: Vec<String> =
                    rest.iter().filter(|a| !matches!(a.as_str(), "on" | "off" | "enable" | "disable")).cloned().collect();
                if !pets.is_empty() {
                    validate(&pets)?;
                }
                autostart::run(rest)?;
                return Ok(0);
            }
            "--autostart" => autostarted = true,
            "ball" => actions.push(Action::Ball),
            "yarn" | "string" => actions.push(Action::Yarn),
            "bye" | "remove" | "rm" => actions.push(Action::Bye),
            "clear" => actions.push(Action::Clear),
            "style" => actions.push(Action::Style),
            "-H" | "--height" => {
                let n = next.and_then(|n| n.parse::<u16>().ok()).ok_or("--height needs a number of lines")?;
                strip = n.clamp(4, 30);
                i += 1;
            }
            "zoo" | "all" | "everyone" => {
                requests.extend(VARIANTS.iter());
            }
            "--ascii" => style = app::Style::Ascii,
            "--check" => {}
            "-p" | "--pane" => {
                let lines = next.and_then(|n| n.parse::<u16>().ok());
                if lines.is_some() {
                    i += 1;
                }
                pane = Some(lines.unwrap_or(12).max(8));
            }
            _ => {
                if let Ok(n) = arg.parse::<u32>() {
                    if n == 0 || n > 50 {
                        return Err("count must be between 1 and 50".into());
                    }
                    pending_count = Some(n);
                } else if let Some(species) = Species::parse(arg) {
                    // Optional variant right after the species.
                    let variant = next.and_then(|n| find_variant(species, n));
                    if variant.is_some() {
                        i += 1;
                    }
                    for _ in 0..pending_count.take().unwrap_or(1) {
                        let v = variant.unwrap_or_else(|| {
                            let vs: Vec<_> = variants_of(species).collect();
                            *rng.pick(&vs)
                        });
                        requests.push(v);
                    }
                } else if let Some(v) = VARIANTS.iter().find(|v| v.key.eq_ignore_ascii_case(arg)) {
                    // `pet calico` works too.
                    for _ in 0..pending_count.take().unwrap_or(1) {
                        requests.push(v);
                    }
                } else {
                    return Err(format!("unknown pet '{arg}'. Try `pet list` to see them all."));
                }
            }
        }
        i += 1;
    }
    if pending_count.is_some() {
        return Err("a count must be followed by a pet, e.g. `pet 3 cats`".into());
    }

    if args.iter().any(|a| a == "--check") {
        return Ok(0);
    }

    if want_list {
        print_list(style);
        return Ok(0);
    }

    if want_shell {
        if pane.is_some() || !actions.is_empty() {
            return Err("`pet shell` can't be combined with --pane, ball, bye …".into());
        }
        if !std::io::stdout().is_terminal() || !std::io::stdin().is_terminal() {
            return Err("`pet shell` needs an interactive terminal".into());
        }
        if requests.is_empty() {
            requests.push(rng.pick(VARIANTS));
        }
        #[cfg(unix)]
        {
            let code = shell::run(&requests, style, strip)?;
            // Started from a shell startup file: report success whatever the
            // inner shell's exit code, so the outer shell exits too.
            return Ok(if autostarted { 0 } else { code });
        }
        #[cfg(not(unix))]
        return Err("`pet shell` isn't available on Windows yet. Split your Windows Terminal \
                    (Alt+Shift+-) and run `pet` in the small pane instead."
            .into());
    }

    // Inside a `pet shell`: send the pets down to the strip instead of
    // taking over the screen.
    #[cfg(unix)]
    if pane.is_none() {
        if let Some(path) = shell::host_file() {
            return talk_to_shell(&path, requests, &actions, &mut rng).map(|_| 0);
        }
    }

    if !actions.is_empty() {
        return Err("`pet ball`, `pet bye` etc. only work inside `pet shell`. Start one with `pet shell`.".into());
    }

    if let Some(lines) = pane {
        return open_tmux_pane(&args, lines).map(|_| 0);
    }

    if !std::io::stdout().is_terminal() {
        return Err("needs an interactive terminal".into());
    }

    if requests.is_empty() {
        requests.push(rng.pick(VARIANTS));
    }

    let (w, h) = crossterm::terminal::size().map_err(|e| e.to_string())?;
    app::App::new(&requests, style, w, h, false).run().map_err(|e| e.to_string())?;
    Ok(0)
}

#[cfg(unix)]
fn talk_to_shell(
    path: &std::path::Path,
    mut requests: Vec<Request>,
    actions: &[Action],
    rng: &mut Rng,
) -> Result<(), String> {
    use shell::Command as C;
    if requests.is_empty() && actions.is_empty() {
        requests.push(rng.pick(VARIANTS));
    }
    let mut cmds = Vec::new();
    for v in &requests {
        cmds.push(C::Spawn { species: v.species, variant: v.key });
    }
    for a in actions {
        cmds.push(match a {
            Action::Ball => C::Ball,
            Action::Yarn => C::Yarn,
            Action::Bye => C::Remove,
            Action::Clear => C::Clear,
            Action::Style => C::Style,
        });
    }
    shell::send(path, &cmds)?;
    for v in &requests {
        println!("🐾 a {} {} is on the way", v.key, v.species.name());
    }
    Ok(())
}

/// Parse `args` without running anything, to catch typos early.
fn validate(args: &[String]) -> Result<(), String> {
    for a in args {
        if a == "shell" || a == "autostart" || a == "--autostart" {
            return Err(format!("'{a}' can't be used here; just list pets, e.g. `pet autostart cat dog`"));
        }
    }
    // `--check` makes run() stop right after parsing.
    let mut check = args.to_vec();
    check.push("--check".into());
    run(check).map(|_| ())
}

/// Re-run ourselves (minus --pane) in a new tmux pane at the bottom.
fn open_tmux_pane(args: &[String], lines: u16) -> Result<(), String> {
    if std::env::var_os("TMUX").is_none() {
        return Err("--pane only works inside tmux. Run `pet` without --pane for full screen.".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = vec![shell_quote(&exe.to_string_lossy())];
    let mut skip_next = false;
    for (i, a) in args.iter().enumerate() {
        if skip_next {
            skip_next = false;
            continue;
        }
        if a == "-p" || a == "--pane" {
            if args.get(i + 1).map(|n| n.parse::<u16>().is_ok()).unwrap_or(false) {
                skip_next = true;
            }
            continue;
        }
        cmd.push(shell_quote(a));
    }
    let status = Command::new("tmux")
        .args(["split-window", "-v", "-d", "-l", &lines.to_string(), &cmd.join(" ")])
        .status()
        .map_err(|e| format!("could not run tmux: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("tmux split-window failed".into())
    }
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

fn print_list(style: app::Style) {
    let color = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    // Pixel art needs colour; without it, fall back to ASCII.
    let pixels = color && style == app::Style::Pixel;
    for species in Species::ALL {
        let vs: Vec<_> = variants_of(species).collect();
        println!("\n{}", species.name().to_uppercase());
        // Print the variants side by side, sitting.
        let arts: Vec<Vec<String>> = vs.iter()
            .map(|v| if pixels { pixel::sprite_lines(v, Pose::Sit) } else { app::sprite_lines(v, Pose::Sit, color) })
            .collect();
        let height = arts.iter().map(|a| a.len()).max().unwrap_or(0);
        let width: usize = 16;
        for row in 0..height {
            let mut line = String::from("  ");
            for art in &arts {
                // Bottom-align the sprites.
                let offset = height - art.len();
                let plain_w;
                if row >= offset {
                    let s = &art[row - offset];
                    line.push_str(s);
                    plain_w = strip_len(s);
                } else {
                    plain_w = 0;
                }
                line.push_str(&" ".repeat(width.saturating_sub(plain_w)));
            }
            println!("{}", line.trim_end());
        }
        let mut names = String::from("  ");
        for v in &vs {
            names.push_str(&format!("{:<width$}", v.key));
        }
        println!("{}", names.trim_end());
        for v in &vs {
            println!("    pet {} {:<10} {}", species.name(), v.key, v.desc);
        }
    }
    println!();
}

/// Visible width of a string that may contain ANSI colour codes.
fn strip_len(s: &str) -> usize {
    let mut n = 0;
    let mut in_esc = false;
    for c in s.chars() {
        if in_esc {
            if c == 'm' {
                in_esc = false;
            }
        } else if c == '\x1b' {
            in_esc = true;
        } else {
            n += 1;
        }
    }
    n
}
