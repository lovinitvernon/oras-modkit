# Contributing to these docs

These docs are community-managed. Nobody owns a page, and you don't need to ask before
changing one. If something here is wrong, missing or out of date, fix it.

## What you can do

- **Add**: a guide, an example mod, a tip, a function name you worked out, a step that tripped you up.
- **Correct**: anything that is wrong, unclear or no longer true for v1.4 or for the current oras-modkit.
- **Remove**: anything out of date, duplicated or misleading. Say why in the pull request.

## How

1. Click **Edit this page on GitHub** at the bottom of a guide, or edit the file under
   [docs/](../docs) in the repository.
2. GitHub makes a fork for you if you need one. Make your change and open a pull request.
3. Say in a line what you changed and why. Small pull requests are the easiest to merge.

GitHub Pages publishes the committed `docs/` directory on `main`. The Markdown guides
are the source for their HTML pages. Use the existing generator to refresh the site from
the checked-in mappings and schema without refreshing the underlying data.

```sh
python -I tools/generate.py --site-only
```

Review the HTML diff and commit the generated pages with their sources. The hub Actions
maintain the community listing separately. Refreshing mappings is a separate change that
should record the input eonRS and ORAS Decomp revisions.

## Which file to change

| You want to change | Edit |
|---|---|
| the [modding guide](modding.md), the [host guide](host.md) or this page | `docs/modding.md`, `docs/host.md`, `docs/contributing.md` |
| a field on the [game data](https://lovinitvernon.github.io/oras-modkit/data.html) page | the table definitions in [tables.rs](../crates/oras-modkit/src/tables.rs) (then run `oras-mod schema > data/schema.json`) |
| a function's name, area or description | the names come from the eonRS Atlas and oras-decomp: open an issue with the address and what you found; the area rules and the clean-up of descriptions are in [generate.py](../tools/generate.py) |
| an example mod | [examples/mods/](../examples/mods) |

Pull requests to the code are welcome too: run `cargo test --release` first. The tests that
need a game run only when `ORAS_BASE` and `ORAS_UPDATE` point at your own dump, and are
skipped otherwise.

## A few rules

- Plain, short sentences. Write for someone doing this for the first time.
- Only facts you know. If you are not sure, say so on the page ("likely", "only tried on Alpha Sapphire").
- **Never post the game's files, its text, its code (decompiled or not), its assets, keys,
  or anything that unlocks paid content.** Names, addresses, sizes and your own explanations are fine.
  An example mod may only contain your own files and `.bps` patches, never a game file.
- No personal details: yours or anyone else's.
- Be kind in reviews and issues.
- Mods themselves are not added here by pull request: [submit a mod](modding.md#sharing-your-mod) instead.
