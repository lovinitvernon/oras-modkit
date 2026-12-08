# The community mod hub

A list of mods made by the community, shown on the site's
[Mods page](https://lovinitvernon.github.io/oras-modkit/mods.html).

## How the list works

- [`mods.json`](mods.json) is the list. Each entry names a GitHub repository. The hub never
  stores a mod's file and never pins a version.
- Every hour, and after each change to the list, the **Hub resolve** Action
  ([`tools/hub.py`](../tools/hub.py) `resolve`) looks up each repository's latest release,
  downloads its `.zip`, reads the `mod.toml` inside and writes
  [`docs/hub/resolved.json`](../docs/hub/resolved.json). The Mods page reads that file.
- A release counts when it is not a draft or a pre-release. Publish a new release and the
  list follows within the hour.
- A repository with no release yet shows as *coming soon*; a latest release with no valid
  mod shows as a *bad package*, with the reason.
- An entry may also have:
  - `tag_prefix`, for a repository that releases several mods (only the newest release whose tag starts with it counts);
  - `asset`, a pattern such as `my-mod-*.zip`, for a release with several `.zip` files.

`resolved.json` is generated. Never edit it by hand.

## Submit a mod

1. Make a release in your **public** repository with your mod's `.zip` attached. The zip holds
   `mod.toml` at its root or in its one top folder, with `id`, `name`, `author`, `version`,
   `game` and `type` (see the [modding guide](../docs/modding.md)).
2. Open the [Submit a mod](https://github.com/lovinitvernon/oras-modkit/issues/new?template=submit-mod.yml)
   form, give the repository and tick the three boxes.
3. The **Hub submit** Action checks it and answers on the issue within a minute or so. There is
   no review step: a good submission is listed at once.

A submission is turned down when:

- the repository is already listed, or a listed mod already has the same id;
- the repository is not public, has no release, or its release has no valid mod;
- a box is not ticked.

## The warnings

Nobody reviews community mods. Each card says what the mod can do:

| Warning | What it means |
|---|---|
| `patches_code` | It patches the game's code (`code/`) |
| `custom_code` | It carries its own machine code (a blob in `code/`) that runs on your 3DS |
| `replaces_files` | It replaces game files or adds files (`assets/`) |
| `no_license` | Its repository names no licence |
| `new_repo` | Its repository or its owner's account is less than 30 days old |

The hub cannot see your game, so it cannot check a package for game files. oras-modkit and the
eonRS launcher refuse a mod with an unmodified game file when you build or install it. Only
install what you trust.

## Report a mod

Use the [Report a mod](https://github.com/lovinitvernon/oras-modkit/issues/new?template=report-mod.yml)
form for a mod that carries the game's files, unlocks content the player has not bought, or is
harmful. An owner can take it off the list.

## Removing your mod

Open a pull request that deletes your entry from `mods.json`, or use the report form.
