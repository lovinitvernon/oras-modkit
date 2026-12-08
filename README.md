# oras-modkit

Tools to mod Pokémon Alpha Sapphire (AS) and Omega Ruby (OR) **v1.4** from your own game
dump. This repository holds no game files, bytes or assets, and nothing here needs them
except at the moment you build: they are read from your dump.

1. **Mappings reference** (`docs/`, GitHub Pages; `include/oras_mappings.h`;
   `data/mappings.json`): functions, globals and struct fields with AS/OR addresses, size,
   module, confidence and a one-line description, by topic.
2. **Mod format**: a folder with `mod.toml` plus `data/*.toml` (tables and text),
   `assets/` (new files or `.bps` patches) and `code/*.toml` (code.bin patches). See
   [docs/modding.md](docs/modding.md).
3. **`oras-mod`**, a command-line builder and Rust library (`oras-modkit`). It applies
   enabled mods in load order, reports conflicts, and writes a Luma3DS LayeredFS folder
   (`luma/titles/<title id>/romfs` + `code.ips`).
4. **Examples**: [`examples/mods/torchic-buff`](examples/mods/torchic-buff) (stats and
   learnset) and [`examples/mods/ember-rename`](examples/mods/ember-rename) (text), plus
   [`examples/luma-shiny`](examples/luma-shiny), a C program using the header.

## Build and use

```sh
cargo build --release
target/release/oras-mod build --game base.3ds --update v1.4-update.cia --mods examples/mods --out build
```

Your containers must be decrypted (GodMode9). `--game` may also be a folder of extracted
files. eonrs-loader from eonRS-git reads code.bin and the ExHeader; it is a path dependency
(`../eonRS-git/crates/eonrs-loader`), so check eonRS-git out next to this repository.

## Layout

| path | what |
|---|---|
| `crates/oras-modkit` | library: RomFS reader, GARC, LZ11, text, tables, mods, build |
| `crates/oras-mod` | the `oras-mod` command |
| `tools/generate.py` | builds `data/mappings.json`, `docs/*.html` and `include/oras_mappings.h` |
| `docs/` | GitHub Pages site (Settings → Pages → `main` / `docs`) and `modding.md` |
| `examples/` | example mods and the C header example |

## Tests

```sh
cargo test                                    # unit and synthetic tests, no game needed
ORAS_BASE=base.3ds ORAS_UPDATE=update.cia cargo test --release   # adds round trips on your dump
```

On a dump, the round-trip tests read every table and write it back unchanged, and check the
result is byte-identical to the original. This covers personal data, learnsets, evolutions,
moves, items, trainers, encounters, and every English game-text and story-text file. The same
tests then build the example mods and a code patch. One test checks the repository holds no
game-like files.

## Mappings

```sh
python -I tools/generate.py --counts          # topic counts
python -I tools/generate.py --atlas ../eonRS/tools/game_knowledge --decomp ../oras-decomp
```

Inputs: eonRS Atlas records with `STATIC_VERIFIED` / `RUNTIME_VERIFIED` (the bulk
`auto_clones` / `auto_thunks` records are left out unless `--include-bulk` is given), and
oras-decomp's matched functions, `symbols.txt`, OR address map, vtables and `Unk_*` layouts.

| confidence | meaning |
|---|---|
| `matched` | oras-decomp compiles it to the game's exact bytes (fields/vtables: used by such code) |
| `verified` | Atlas `STATIC_VERIFIED` or `RUNTIME_VERIFIED` |
| `guessed` | in oras-decomp's headers or symbols, not yet proven |

Confidence is about the address, offset and size. Most names are placeholders or candidates.

## Legal

Pokémon is a trademark of Nintendo, Creatures and GAME FREAK. This project is not affiliated
with them. Use your own legally obtained copy of the game. Table layouts follow the community's
documentation of the formats (pk3DS). The code here is written from scratch.
