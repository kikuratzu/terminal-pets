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

## Usage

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

### Keep working while your pets play (tmux)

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
