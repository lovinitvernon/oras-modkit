# ORAS ModKit development

Use [README.md](README.md) for build and generator usage when relevant.
The [eonRS roadmap](../eonRS-Git/docs/ROADMAP.md) owns shared platform acceptance.
Check Git status and recent history before editing. Continue in the existing checkout
and preserve unfinished work.

- [Mod format](docs/modding.md) covers authoring and packaging.
- [Host integration](docs/host.md) covers Launcher and runtime consumers.
- [Community contributions](docs/contributing.md) and [hub](hub/README.md) cover public submissions.
- The Rust library owns mod building. The CLI exposes it to mod authors and hosts.
- Change `tools/generate.py` or its source inputs for mapping updates. Use
  `python tools/generate.py --counts` for a read-only input check. Record the
  eonRS and ORAS Decomp revisions when refreshing generated mappings.
- Use `cargo test --offline` for cached local validation. Keep tests that use
  local game inputs separate from synthetic checks when reporting coverage.
- Keep proprietary inputs, derived game assets, saves and player settings local.
