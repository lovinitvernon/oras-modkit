# Implementing an oras-modkit host

A **host** is anything that loads oras-modkit mods into Pokémon Alpha Sapphire or Omega Ruby
v1.4. There are two today:

- **`oras-mod build`**, which turns mods into a Luma3DS LayeredFS folder (`romfs/` and
  `code.ips`) for a real 3DS or an emulator.
- **The native eonRS Player Launcher**, which lists, checks and orders mods, then invokes
  `oras-mod` to build the RomFS overlay for Play. See [Where hosts differ today](#where-hosts-differ-today).

This page is what every host must do, so that a mod behaves the same everywhere. A host can
use the Rust crates below or write its own code against the same rules. It passes when the
example mods and the tests in [Tests a host should pass](#10-tests-a-host-should-pass) pass.

Every mod sees the same things on every host, and they are all about the game:

| A mod reaches | Through | Never |
|---|---|---|
| game tables (Pokémon, moves, items, trainers, encounters) | `data/*.toml`, by field name | record offsets or GARC indices |
| game text | `[text.game.<file>]` / `[text.story.<file>]` by line number | encrypted text bytes |
| game files | their RomFS path under `assets/`, whole or as a `.bps` patch | a host's own folders |
| game code | `code/*.toml`, by mapping name or address, checked against the code.bin hash | a host's own symbols |

## 1. The pieces

| | What |
|---|---|
| [`oras-modkit`](../crates/oras-modkit) (Rust library) | game files from the player's own dump, the table formats, names, `mod.toml`, applying mods, writing LayeredFS |
| [`oras-mod`](../crates/oras-mod) (CLI) | the library on the command line: `build`, `check`, `text`, `schema` |
| [`data/mappings.json`](../data/mappings.json) | names, AS and OR addresses, sizes and ARM/Thumb mode of game functions |
| [`data/schema.json`](../data/schema.json) | every table, field and text file a data mod can name (`oras-mod schema`) |
| [`examples/mods`](../examples/mods) | the example mods every host must load |
| `eonrs-mods` (in eonRS) | the Launcher mod manager for folders and ZIPs, saved order and conflict reporting |

The library is MIT or Apache-2.0 and links into any Rust host. Other languages can run
`oras-mod` and read the `build-report.json` it writes.

## 2. The player's game

A host reads only the player's own decrypted dump, `.3ds`/`.cci`/`.cia` plus the v1.4 update
`.cia`, or an extracted folder (`exefs/code.bin`, `exheader.bin`, `romfs/`). It must check that
code.bin is v1.4 by its SHA-256 and pick the game from it:

| game | title ID | code.bin SHA-256 |
|---|---|---|
| Alpha Sapphire | `000400000011C500` | `d0e00228973241650f05a0dd01e4a2f798b23b58426521ea14195ce01caf938e` |
| Omega Ruby | `000400000011C400` | `ff2ce8f4e95ce7dd0448629be43a8e6524df8ed81a848f52bddc5da06ffd7e80` |

`GameFiles::open(base, Some(update))` does both. A host never ships, downloads or caches the
game's files anywhere but the player's own machine.

## 3. Finding and checking mods

A mod is a folder (or, in the launcher, a `.zip`) with `mod.toml` at its root:

```toml
id = "torchic-buff"            # lowercase a-z, 0-9, - and _
name = "Torchic buff"
author = "you"
version = "1.0.0"
game = "both"                  # as, or or both
type = "data"                  # data, assets, code, or a list of them
load_order = 10                # optional, default 0
dependencies = ["other-mod"]   # optional
enabled = true                 # optional, default true
language = "en"                # optional: the language of names in data/
description = "..."            # optional
```

A host must:

1. **Refuse unknown keys** and say which key is wrong.
2. **Refuse a folder that `type` leaves out**: `data/` needs `data`, `assets/` needs `assets`,
   `code/` needs `code`. When `type` is missing, take it from the folders.
3. **Refuse two mods with the same id.**
4. **Skip mods for the other game** (`game`) and disabled mods, and say so.
5. **Refuse unmodified game files.** A mod file whose bytes equal any of the game's files
   (compare SHA-256 of files with the same size) is an error naming that game file. Mods
   carry changed files or `.bps` patches only.

`oras_modkit::discover(mods_dir, game)` does 1 to 4 and returns the mods in load order. The
build does 5.

## 4. Load order and dependencies

- Mods load by `load_order`, then by id. A host that lets the player reorder mods saves that
  order and uses it instead, putting new mods by `load_order`.
- A dependency must be present, enabled and **earlier** in the order. If it is not, the
  dependent mod is an error (`needs 'x' to load first`).
- Within a mod: `assets/` first, then `data/*.toml` by file name, then `code/*.toml` by file name.

## 5. Applying data and assets

| Mod content | What the host does |
|---|---|
| `assets/<path>` | the file at RomFS `<path>` becomes the mod's file |
| `assets/<path>.bps` | the file at `<path>` becomes the patch applied to the **original** file; a patch for a file the game lacks is an error |
| `data/*.toml` | each field is set on the current table (the original plus earlier mods), and the table's file is rebuilt |
| `[text.*.<file>]` | each line is replaced; other lines stay as they were |

Names in `data/` (species, moves, items, abilities, types) are looked up in the **original**
game text in the mod's `language`, so a mod that renames a move does not break another that
names it. Table files must rebuild byte for byte when nothing changes.

Write only the files that changed. For Luma3DS that is
`luma/titles/<title ID>/romfs/<path>`; a runtime can lay them over the game's RomFS
instead. `Workspace::write` does the Luma3DS layout.

## 6. Conflicts

Two mods change the same thing when they touch the same:

| key | example |
|---|---|
| table field | `personal/255/base_spe`, `move/52/power`, `trainer/12/class` |
| list | `learnset/255`, `evolutions/255`, `trainer/12/team`, `encounter/<zone>/<group>` |
| text line | `text/game/14/52` (file 14, line 52) |
| whole file | `file:a/0/1/3` (a whole-file asset against any other change to that file) |
| code | `code:0x00168F48` (overlapping bytes) |

The **later** mod wins and the host reports every conflict. A host may offer a strict mode
that stops on the first one instead (`BuildOptions { deny_conflicts: true }`,
`oras-mod build --deny-conflicts`).

## 7. Code patches

`code/*.toml` patches code.bin (see the [modding guide](modding.md#codetoml)).

- Resolve a `target` name from the mappings for the player's game, or take the address given.
- Refuse a patch longer than the function, outside `.text`, overlapping another patch of the
  same mod, or a `hook` on a Thumb function.
- Refuse the patch when `game_version`, `code_sha256` or `original_sha256` does not match.
- **Luma3DS hosts** write `luma/titles/<title ID>/code.ips`. Functions in a CRO (`DllBattle`,
  `DllField`, …) cannot be patched this way, and a host must say so instead of ignoring them.
- **Runtime hosts** may apply the same bytes to the loaded code.bin, or map each patch to a
  hook. The native eonRS Play path mounts RomFS overlays. Runtime code patching requires
  separate integration and validation.

## 8. What a host reports

After applying mods, a host reports the game, the mods in the order applied, every conflict
and its winner, the files written and the number of code patches. `oras-mod build` writes this
as `build-report.json`:

```json
{ "game": "Alpha Sapphire v1.4", "title_id": "000400000011C500",
  "mods": ["torchic-buff", "ember-rename"], "conflicts": [],
  "romfs_files": ["a/0/7/3", "a/1/9/1", "a/1/9/5"], "code_patches": 0, "output": "build" }
```

## 9. Files a host keeps

| File | What |
|---|---|
| the mods folder | what the player put in; the host never changes a mod |
| the order and switches | e.g. eonRS keeps `EnabledMods` and `ModOrder` in its settings.json |
| an index of the game's file hashes | optional, to check for game files without rereading the dump (eonRS: `original-hashes.json`, paths and hashes only) |
| the output | for Luma3DS, `luma/` and `build-report.json` |

Nothing of the game goes anywhere but the player's machine.

## 10. Tests a host should pass

1. `cargo test --release` in this repository: the formats, the mod rules and conflicts on synthetic data.
2. The same with `ORAS_BASE` and `ORAS_UPDATE` set to your own dump: every table GARC and every
   English text file must rebuild byte for byte, and the examples must build.
3. Load [examples/mods](../examples/mods) and check that:
   - Torchic has base Speed 70 and Speed Boost, and learns Double Kick at 9 and Flame Charge at 15;
   - move 52 is named "Cinder" with the new description;
   - there are no conflicts, and enabling a second mod that sets Torchic's Speed reports one, with the later mod winning;
   - a mod containing a copy of a game file is refused.

## Where hosts differ today

| | `oras-mod build` | eonRS launcher |
|---|---|---|
| `.zip` mods | no, folders only | yes |
| order | `load_order`, then id | the player's saved order (new mods by `load_order`) |
| missing dependency | error, nothing built | shown on the mod; the mod stays listed |
| `author` | required | optional |
| id with capital letters | accepted | refused |
| applies mods | yes | builds and mounts enabled data and asset overlays with the bundled builder. Code patches require a runtime hook. |

These should converge. If you change one host, check this table and say in the pull request
which way you moved.
