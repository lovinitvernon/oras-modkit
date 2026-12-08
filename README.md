# oras-modkit

A mappings reference for Pokémon Alpha Sapphire (AS) and Omega Ruby (OR) **v1.4**: functions,
globals and struct fields with their AS address, OR address, size, module (code.bin or a CRO),
confidence and a one-line description, grouped by topic.

- **Site:** `docs/` (GitHub Pages: Settings → Pages → Deploy from branch → `main` / `docs`).
- **C header:** [`include/oras_mappings.h`](include/oras_mappings.h).
- **Data:** [`data/mappings.json`](data/mappings.json).
- **Example mod:** [`examples/luma-shiny`](examples/luma-shiny), a Luma3DS code patch built from the header.

Everything here is names, addresses and sizes. There are no game bytes, code, tables or assets in
this repository, and none are needed to build it.

## Confidence

| | meaning |
|---|---|
| `matched` | [oras-decomp](../oras-decomp) compiles the function from C++ to the game's exact bytes. For a field or vtable: used by such a function. |
| `verified` | the eonRS Atlas lists it as `STATIC_VERIFIED` or `RUNTIME_VERIFIED`. |
| `guessed` | a layout, vtable or symbol in oras-decomp that no matched function proves yet. |

Confidence is about the address, offset and size, not the name. Most names are placeholders
(`f_DllBattle_0001BC48`, `sub_…`, `Unk_…`). Names such as `kIsShiny` are candidates from other
projects that the Atlas checked against the code; field names are guesses.

## Addresses

- code.bin: virtual address (code.bin is loaded at `0x00100000`).
- CRO (`DllBattle`, `DllField`, …): offset in the module file. Add the load base at run time.
- OR: from oras-decomp's `config/or-v1.4/map.csv`. Blank when unknown (vtables, CRO data);
  `≠` on the site marks a function whose code differs between the games.
- Function sizes include the literal pool.

## Regenerate

```sh
python -I tools/generate.py --counts                       # topic counts only
python -I tools/generate.py \
    --atlas  ../eonRS/tools/game_knowledge \
    --decomp ../oras-decomp
```

Inputs, read only:

- eonRS Atlas: `tools/game_knowledge/records.json` and `records/*.json`, entries with
  `STATIC_VERIFIED` or `RUNTIME_VERIFIED`. The bulk `auto_clones` / `auto_thunks` records
  (unnamed machine-code clones and branch thunks, about 17,800) are left out; add them with
  `--include-bulk`.
- oras-decomp: `config/as-v1.4/{matched.csv,symbols.txt,functions.csv,ctors.csv,vtables.csv}`,
  `config/or-v1.4/{map.csv,functions.csv}`, the `Unk_*` layouts in `include/`, and the comment
  above each matched function in `src/` (its description).

Topics come from the module (`DllBattle*` → Battle, `DllBag` → Items, …), then the Atlas record's
name, file and summary. What fits no topic is on the Other page.

## Legal

Pokémon is a trademark of Nintendo, Creatures and GAME FREAK. This project is not affiliated with
them. You need your own copy of the game.
