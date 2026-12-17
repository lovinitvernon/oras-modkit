# Modding Pokémon Alpha Sapphire / Omega Ruby v1.4 with oras-modkit

A mod is a folder. `oras-mod build` reads your own game, applies every enabled mod in load
order, and writes a folder for Luma3DS's game patching (LayeredFS). Mods contain your
changes only. They never contain the game's files.

```
my-mod/
  mod.toml          required
  data/*.toml       edits to game tables and text
  assets/...        replacement files by RomFS path, or .bps patches
  code/*.toml       code.bin patches
```

## Choose a host

| Component | Role and status |
|---|---|
| ORAS ModKit | Implemented CLI and Rust library. Builds table, text, RomFS asset and supported code.bin patches into Luma3DS output for AS/OR v1.4. |
| Native eonRS Player Launcher | Implemented mod selection, ZIP installation, saved order and RomFS overlays for enabled data and asset mods. Packaged modded play was verified on Alpha Sapphire v1.4. |
| Native code mods | Experimental integration area. Code patches can be built for Luma3DS. Native Play requires a separate hook and does not apply code patches. |
| Mod Studio | Planned authoring, editing, preview and testing workflow using ModKit formats. |
| Game Knowledge | Existing eonRS records and World Atlas evidence describe game behavior and supply verified mapping inputs. |

Follow the [eonRS roadmap](https://github.com/lovinitvernon/eonRS/blob/main/docs/ROADMAP.md)
for native acceptance and Studio milestones.

## Play with native eonRS

Use a local native player package with `oras-mod.exe` beside `eonrs-cli.exe`.
In Launcher **Settings**, check the mods folder. The default is
`%LOCALAPPDATA%\eonRS\mods`. Add an unpacked mod folder there or drop a trusted
ZIP on the **Mods** page. Enable and order the mods, then select **Play**.
The Launcher builds a RomFS overlay for that launch. Disable the mods and
relaunch to play with the base files.

Try [torchic-buff](../examples/mods/torchic-buff) for a table edit or
[ember-rename](../examples/mods/ember-rename) for a text edit.

## Building

You need a decrypted dump of your own cartridge or eShop copy (`.3ds`, `.cci` or `.cia`; decrypt
it with GodMode9) and the v1.4 update CIA. Then run:

```sh
oras-mod build --game "Alpha Sapphire.3ds" --update "v1.4 update.cia" --mods mods/ --out build/
```

Copy `build/luma` to the root of the SD card. Hold SELECT while the 3DS starts, turn on
**Enable game patching** in the Luma3DS menu, then start the game. The output is laid out as:

```
build/luma/titles/000400000011C500/romfs/a/1/9/5   (changed RomFS files only)
build/luma/titles/000400000011C500/code.ips        (if a mod patches code)
build/build-report.json                            (mods, conflicts, files written)
```

The title is `000400000011C500` for Alpha Sapphire and `000400000011C400` for Omega Ruby. The
game you give decides which one: the tool checks the SHA-256 of `code.bin` against v1.4.

`--game` can also be a folder of extracted files (`exefs/code.bin`, `exheader.bin`,
`romfs/`). Add `--deny-conflicts` to stop on a conflict instead of letting the later mod win.
`oras-mod check --mods mods/` validates manifests and order without the game. To find a line
to edit, use `oras-mod text --game ... --update ... game 14 50 5`.

## mod.toml

```toml
id = "torchic-buff"          # letters, digits, - and _; unique
name = "Torchic buff"
author = "you"
version = "1.0.0"
game = "both"                # as, or, or both
type = "data"                # data, assets, code, or a list: ["data", "assets"]
load_order = 10              # lower loads first; ties go by id
enabled = true               # optional, default true
language = "en"              # names and text: en, fr, it, de, es, ko, ja, ja-kanji
description = "..."          # optional
```

`type` says which folders the mod uses: `data` for `data/*.toml`, `assets` for `assets/`,
`code` for `code/*.toml`. It is optional here, but a mod with a folder its `type` leaves out
is an error. Declare `type` explicitly for the native Player Launcher.

## data/*.toml

Each file holds sections of `[kind.key]`. Keys and values take names from your game's text
in the mod's language (`torchic`, `"Speed Boost"`, `"Rare Candy"`) or numbers. Case, spaces
and punctuation are ignored, so `mr-mime` finds Mr. Mime. Names are always read from the
*original* text, so a mod that renames a move does not break another mod that names it.

### Pokémon: `[pokemon.<species>]`

`<species>` is a name or number. `<species>#<form>` selects a form, for example
`[pokemon."deoxys#1"]`.

| field | range |
|---|---|
| `base_hp`, `base_atk`, `base_def`, `base_spe`, `base_spa`, `base_spd` (`base_speed`, `base_attack`, … also work) | 0–255 |
| `type1`, `type2` | type name |
| `ability1`, `ability2`, `ability_hidden` | ability name |
| `item1`, `item2`, `item3` | held item (50 %, 5 %, 1 %) |
| `catch_rate`, `evo_stage`, `gender` (`gender_ratio`), `hatch_cycles`, `base_friendship`, `exp_growth`, `egg_group1`, `egg_group2`, `escape_rate`, `form_count` | 0–255 |
| `ev_hp` … `ev_spd` | 0–3 |
| `color` | 0–63 |
| `base_exp`, `height`, `weight` | 0–65535 |
| `tmhm`, `type_tutors`, `special_tutors` | list of bit numbers, replaces the whole set |
| `learnset` | list of `{ level, move }`: replaces the whole level-up list |
| `evolutions` | list of up to 8 `{ method, species, level / item / move / argument }` |

```toml
[pokemon.torchic]
base_speed = 70
ability2 = "Speed Boost"
learnset = [{ level = 1, move = "Scratch" }, { level = 9, move = "Double Kick" }]
```

### Moves: `[move.<move>]`

`type`, `quality`, `category`, `power`, `accuracy`, `pp`, `priority`, `hit_min`, `hit_max`,
`inflict`, `inflict_chance`, `inflict_duration`, `turn_min`, `turn_max`, `crit_stage`, `flinch`,
`effect`, `recoil`, `healing`, `target`, `stat1`–`stat3`, `stat1_stage`–`stat3_stage`,
`stat1_chance`–`stat3_chance`, `flags`.

### Items: `[item.<item>]`

`price` (in money, a multiple of 10), `held_effect`, `held_argument`, `natural_gift_effect`,
`fling_effect`, `fling_power`, `natural_gift_power`, `packed`, `effect_field`,
`effect_battle`, `sort_index`, `cure_inflict`, `ev_hp` … `ev_spd`, `heal_amount`, `pp_gain`,
`friendship1`–`friendship3`.

### Trainers: `[trainer.<number>]`

`class`, `battle_type`, `item1`–`item4`, `ai`, `healer`, `money`, `prize`, and `team`, a list
of 1–6 `{ species, level, form, iv, ability, gender, item, moves = [...] }`. Whether the
team stores items and moves follows the list: give `item` or `moves` to any member and the
trainer stores them for all of them.

### Wild encounters: `[encounter.<zone>]`

Give a whole group, in slot order, as `{ species, min, max, form }` (`species = 0` or `"none"`
leaves a slot empty):

| group | slots |
|---|---|
| `grass`, `tall_grass` | 12 |
| `swarm`, `old_rod`, `good_rod`, `super_rod` | 3 |
| `surf`, `rock_smash`, `horde1`, `horde2`, `horde3` | 5 |

Only zones that already have wild Pokémon can be edited (150 zones in v1.4). The tool also
updates the game's second copy of the table, and refuses a zone whose two copies differ.

### Text: `[text.game.<file>]` and `[text.story.<file>]`

The keys are line numbers. Game text is `a/0/7/x` and story text is `a/0/8/x` of the mod's
language. Useful game text files:

| file | holds |
|---|---|
| 14 / 16 | move names / descriptions |
| 18 | type names |
| 21 / 22 | trainer classes / names |
| 37 | ability names |
| 98 | species names |
| 114 / 117 | item names / descriptions |

Escapes: `\n` new line, `\r`, `\c`, `\\`, `\[`. `[VAR XXXX(YYYY,…)]` is a text variable
(hex), and `[RAW XXXX]` is any other character code. `oras-mod text` prints lines in this form,
so you can copy and edit them.

```toml
[text.game.14]
52 = "Cinder"
```

## assets/

Files under `assets/` replace the RomFS file at the same path: `assets/a/0/1/2` replaces
`a/0/1/2`. A new path adds a file. A file ending in `.bps` is a BPS patch against the
**original** file at the path without `.bps`. Its source CRC must match your game.

The tool refuses any mod with an asset whose bytes equal a file of the game. It checks the same
path and every file of the same size. Distribute changes to game files as `.bps` patches.

## code/*.toml

Patches to code.bin, written to `code.ips`. Luma3DS patches code.bin only, so functions in a
CRO (`DllBattle`, `DllField`, …) cannot be patched this way.

```toml
game_version = "1.4"         # optional: refuse other versions
code_sha256 = "..."          # optional: refuse any code.bin but this one

[[patch]]
target = "kIsShiny"          # a name or symbol from the mappings site
replace = "01 00 A0 E3 1E FF 2F E1"   # your bytes: mov r0, #1; bx lr
original_sha256 = "..."      # optional: SHA-256 of the bytes you replace

[[blob]]                     # your own code, placed in a cave
name = "my_hook"
file = "my_hook.bin"         # in code/, assembled for the cave address
at = "kSomeFunctionYouDisabled"   # or address = 0x..., as_address / or_address

[[patch]]
target = "kSomething"
hook = "my_hook"             # writes an ARM branch to the blob
kind = "bl"                  # b (default) or bl
```

A target by name gets the AS or OR address from the mappings, depending on your game. A patch
longer than the target function, a patch outside `.text`, a hook on a function the mappings
list as Thumb, and two
patches of one mod that overlap are all errors. Patches from different mods that overlap are
conflicts.

There is no free space in code.bin. A blob needs a cave that you know the game never runs,
for example a function your own patch has disabled.

## Conflicts

Two mods conflict when they set the same field (`personal/255/base_spe`), the same learnset,
text line, encounter group or code bytes, or when one replaces a whole file (`assets/`) that
another edits. Different fields of the same record do not conflict: both apply.

The later mod in load order wins. Each conflict is printed and listed in
`build-report.json`. With `--deny-conflicts` the build stops at the first one instead.

## Sharing your mod

1. Put the mod in a **public GitHub repository**.
2. Zip the mod folder (`mod.toml` at the root of the zip, or in its one top folder) and attach
   the zip to a **release**. Never include a game file: use a `.bps` patch instead.
3. Fill in the [Submit a mod](https://github.com/lovinitvernon/oras-modkit/issues/new?template=submit-mod.yml)
   form. A check answers within a minute, and the mod appears on the
   [Mods page](https://lovinitvernon.github.io/oras-modkit/mods.html). New releases are picked up within the hour.

See [hub/README.md](../hub/README.md) for the rules and the warnings players see.

## Using it from Rust

```rust
let game = oras_modkit::GameFiles::open(base.as_ref(), Some(update.as_ref()))?;
let (mods, _skipped) = oras_modkit::discover(mods_dir.as_ref(), game.game)?;
let report = oras_modkit::build(&game, &mods, out.as_ref(), Default::default())?;
```

For finer control, `Workspace::apply_mod` applies one mod at a time and `Workspace::write`
writes the output.
