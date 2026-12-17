# oras-modkit
[discord](https://discord.gg/ZtCZ435WhP)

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
5. **Community mods**: a list of mods others have shared, on the
   [Mods page](https://lovinitvernon.github.io/oras-modkit/mods.html). Submit yours with the
   [Submit a mod](https://github.com/lovinitvernon/oras-modkit/issues/new?template=submit-mod.yml)
   form; see [hub/README.md](hub/README.md).

Use the [modding guide](docs/modding.md) for current native Launcher support, Luma3DS
builds and the roles of Mod Studio and Game Knowledge. See the [host guide](docs/host.md)
for integration and [CONTRIBUTING.md](CONTRIBUTING.md) for documentation and publishing.

## Build and use

```sh
cargo build --release
target/release/oras-mod build --game base.3ds --update v1.4-update.cia --mods examples/mods --out build
```

Your containers must be decrypted (GodMode9). `--game` may also be a folder of extracted
files. code.bin and the ExHeader are read by `eonrs-loader` from
[eonRS](https://github.com/lovinitvernon/eonRS), a git dependency pinned to one commit;
Cargo fetches that pinned loader revision. This CLI workflow requires no eonRS desktop application.

## Layout

| path | what |
|---|---|
| `crates/oras-modkit` | library: RomFS reader, GARC, LZ11, text, tables, mods, build |
| `crates/oras-mod` | the `oras-mod` command |
| `tools/generate.py` | builds `data/mappings.json`, `docs/*.html` (including the guides from `docs/*.md`) and `include/oras_mappings.h` |
| `tools/hub.py` | the community mod list: resolves `hub/mods.json` into `docs/hub/resolved.json`, checks submissions |
| `hub/` | the list of community mods and how it works |
| `.github/` | the Submit / Report forms and the hub Actions |
| `docs/` | GitHub Pages site (Settings → Pages → `main` / `docs`); the guides `modding.md`, `host.md`, `contributing.md` |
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
python -I tools/generate.py --atlas ../eonRS-git/config/as-v1.4/knowledge --decomp ../oras-decomp
```

Inputs: eonRS Atlas records (eonRS-git `config/as-v1.4/knowledge/`) with `STATIC_VERIFIED` /
`RUNTIME_VERIFIED` (the bulk `auto_clones` / `auto_thunks` records are left out unless
`--include-bulk` is given; eonRS-git does not track them, so point `--atlas` at a full record
set for that), and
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
