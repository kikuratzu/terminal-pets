# terminal-pets 🐾

Little pets that live in your terminal. They walk around, sit, blink, fall
asleep (with floating `z`s), chase balls and love being clicked. It's like
the "pets" plugins for IntelliJ / VS Code, but for your terminal.

![pets in a terminal](assets/screenshot.png)

Pets are drawn as **pixel art** by default (two pixels per character cell),
or as classic **ASCII art** with `--ascii`.

## Install

You need [Rust](https://rustup.rs). Then:

```bash
cargo install --path .
```

That installs the command **`pet`**.

## Keep using your terminal while the pets play: `pet shell`

```bash
pet shell
```

This starts your normal shell with a strip at the bottom where the pets
live. You type commands exactly as before; the pets walk, sit and nap
underneath.

![pet shell](assets/shell.png)

Inside a pet shell, `pet` talks to the strip instead of taking over the
screen:

```bash
pet dog corgi            # call another pet down
pet zoo                  # everyone!
pet ball                 # throw a ball
pet bye                  # send the newest pet away
pet clear                # send them all away
pet style                # switch pixel art / ASCII art
pet names                # show / hide name tags
exit                     # leave, like any shell
```

- Start with specific pets: `pet shell cat calico dog husky`
- Make the strip taller or shorter: `pet shell --height 10` (default 6)
- Scroll back through output with **Shift+PageUp / Shift+PageDown**
- Want pets every time you open a terminal? Add this to the end of your
  `~/.bashrc` or `~/.zshrc`:

  ```bash
  [ -z "$PET_SHELL" ] && command -v pet >/dev/null && pet shell
  ```

  (Type `exit` to leave the pet shell; you're then in your normal shell.)

`pet shell` works on macOS and Linux. It runs your shell inside a small
terminal emulator, like tmux does, so programs like vim, less and htop work
in it. Your terminal's own mouse scrolling won't scroll the shell's history;
use Shift+PageUp instead.

## Full-screen playground

The command reads like a sentence: **`pet <animal> [variant]`**.

```bash
pet                      # a surprise pet
pet cat                  # a random cat
pet cat calico           # a calico cat
pet dog corgi --name Waffles
pet axolotl
pet 3 cats dog axolotl   # several at once
pet zoo                  # one of every pet
pet list                 # see every pet and variant
pet cat --ascii          # old-school ASCII art
```

### Pets

| Animal    | Variants                                          |
|-----------|---------------------------------------------------|
| `cat`     | `ginger`, `black`, `white`, `calico`, `siamese`   |
| `dog`     | `golden`, `chocolate`, `husky`, `dalmatian`, `corgi` |
| `axolotl` | `pink`                                            |

A variant name on its own works too (`pet husky`), and so do plurals and
short forms (`cats`, `puppy`, `axo`).

### tmux

Inside tmux, add `--pane` and the pets get their own small pane at the bottom
of the window while you keep using your shell:

```bash
pet cat dog --pane       # 12 lines high
pet zoo --pane 8         # pick the height
```

### Keys

| Key          | Action                                   |
|--------------|------------------------------------------|
| `c` `d` `a`  | add a cat / dog / axolotl                |
| `r`          | add a random pet                         |
| `b`, space   | throw a ball (dogs always chase it)      |
| click a pet  | pet it ♥                                 |
| click space  | drop a ball there                        |
| `x`          | remove the newest pet                    |
| `n`          | show / hide name tags                    |
| `s`          | switch between pixel art and ASCII art   |
| `h`          | show / hide the help bar                 |
| `q`, Esc     | quit                                     |

## Notes

- Pixel art uses 24-bit colour when the terminal supports it and falls back
  to the 256-colour palette otherwise (e.g. macOS Terminal.app).
- The pixel art lives in `assets/pixel_pets.txt` as simple letter grids, so
  it's easy to tweak or add new pets.
- There is an unrelated snippet manager also called `pet`. If you have it,
  rename the binary in `Cargo.toml` (for example to `pets`).
- `pet sprites` prints every animation frame, handy if you want to tweak the
  ASCII art in `src/sprites.rs`.
