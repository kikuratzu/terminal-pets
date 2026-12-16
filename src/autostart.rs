//! `pet autostart`: start `pet shell` (with a pet) every time a terminal
//! opens, by adding a small marked block to the shell's startup file.

use std::fs;
use std::path::{Path, PathBuf};

const BEGIN: &str = "# >>> terminal-pets >>>";
const END: &str = "# <<< terminal-pets <<<";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Shell {
    Zsh,
    Bash,
    Fish,
}

fn detect_shell() -> Result<Shell, String> {
    let shell = std::env::var("SHELL").unwrap_or_default();
    let name = Path::new(&shell).file_name().and_then(|n| n.to_str()).unwrap_or("");
    match name {
        "zsh" => Ok(Shell::Zsh),
        "bash" => Ok(Shell::Bash),
        "fish" => Ok(Shell::Fish),
        "" => Err("couldn't tell which shell you use ($SHELL is not set)".into()),
        other => Err(format!(
            "autostart supports zsh, bash and fish, but your shell is {other}. \
             Add `pet shell` to its startup file yourself."
        )),
    }
}

fn home() -> Result<PathBuf, String> {
    std::env::var_os("HOME").map(PathBuf::from).ok_or_else(|| "$HOME is not set".to_string())
}

/// The startup files to edit for a shell.
fn rc_files(shell: Shell, home: &Path) -> Vec<PathBuf> {
    match shell {
        Shell::Zsh => {
            let dir = std::env::var_os("ZDOTDIR").map(PathBuf::from).unwrap_or_else(|| home.to_path_buf());
            vec![dir.join(".zshrc")]
        }
        Shell::Bash => {
            // Linux terminals read ~/.bashrc; macOS Terminal starts login
            // shells, which read ~/.bash_profile.
            let mut v = vec![home.join(".bashrc")];
            if cfg!(target_os = "macos") {
                v.push(home.join(".bash_profile"));
            }
            v
        }
        Shell::Fish => vec![home.join(".config").join("fish").join("config.fish")],
    }
}

fn quote(arg: &str) -> String {
    if arg.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
        arg.to_string()
    } else {
        format!("'{}'", arg.replace('\'', r"'\''"))
    }
}

fn block(shell: Shell, pet_args: &[String]) -> String {
    let mut cmd = String::from("pet shell --autostart");
    for a in pet_args {
        cmd.push(' ');
        cmd.push_str(&quote(a));
    }
    match shell {
        Shell::Fish => format!(
            "{BEGIN}\n\
             # Pets in every new terminal. Remove with: pet autostart off\n\
             if status is-interactive; and not set -q PET_SHELL; and type -q pet\n    \
             {cmd}; and exit\n\
             end\n\
             {END}\n"
        ),
        _ => format!(
            "{BEGIN}\n\
             # Pets in every new terminal. Remove with: pet autostart off\n\
             if [ -z \"$PET_SHELL\" ] && [ -t 0 ] && [ -t 1 ] && command -v pet >/dev/null 2>&1; then\n  \
             {cmd} && exit\n\
             fi\n\
             {END}\n"
        ),
    }
}

/// Remove our block (if any) from `text`.
fn strip_block(text: &str) -> (String, bool) {
    let (Some(start), Some(end)) = (text.find(BEGIN), text.find(END)) else {
        return (text.to_string(), false);
    };
    if end < start {
        return (text.to_string(), false);
    }
    let mut after = end + END.len();
    if text[after..].starts_with('\n') {
        after += 1;
    }
    let mut before = &text[..start];
    // Also drop the blank line we put in front of the block.
    if before.ends_with("\n\n") {
        before = &before[..before.len() - 1];
    }
    (format!("{before}{}", &text[after..]), true)
}

pub fn run(args: &[String]) -> Result<(), String> {
    let (off, pet_args): (bool, &[String]) = match args.first().map(|s| s.as_str()) {
        Some("off" | "remove" | "disable" | "uninstall") => (true, &args[1..]),
        Some("on" | "enable" | "install") => (false, &args[1..]),
        _ => (false, args),
    };
    if off && !pet_args.is_empty() {
        return Err("`pet autostart off` takes no pets".into());
    }
    let shell = detect_shell()?;
    let home = home()?;

    for path in rc_files(shell, &home) {
        let old = fs::read_to_string(&path).unwrap_or_default();
        let (mut text, had) = strip_block(&old);
        if off {
            if had {
                fs::write(&path, text).map_err(|e| format!("could not write {}: {e}", path.display()))?;
                println!("Removed the pet autostart from {}", path.display());
            } else {
                println!("No pet autostart in {}", path.display());
            }
            continue;
        }
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&block(shell, pet_args));
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        fs::write(&path, text).map_err(|e| format!("could not write {}: {e}", path.display()))?;
        println!("🐾 {} pet autostart in {}", if had { "Updated" } else { "Added" }, path.display());
    }
    if !off {
        let which = if pet_args.is_empty() { "a random pet".to_string() } else { pet_args.join(" ") };
        println!("Every new terminal will now open with {which} walking along the bottom.");
        println!("Open a new terminal window to see it. To stop: pet autostart off");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_then_remove_restores_the_file() {
        let original = "export PATH=$HOME/bin:$PATH\nalias ll='ls -l'\n";
        let mut with = original.to_string();
        with.push('\n');
        with.push_str(&block(Shell::Zsh, &[]));
        assert!(with.contains("pet shell --autostart && exit"));
        let (back, had) = strip_block(&with);
        assert!(had);
        assert_eq!(back, original);
    }

    #[test]
    fn replaces_an_existing_block() {
        let first = format!("a\n\n{}b\n", block(Shell::Bash, &["cat".into()]));
        let (stripped, had) = strip_block(&first);
        assert!(had);
        assert_eq!(stripped, "a\nb\n");
    }

    #[test]
    fn quotes_odd_arguments() {
        assert_eq!(quote("calico"), "calico");
        assert_eq!(quote("it's"), r"'it'\''s'");
    }
}
