# luma-shiny: an example code patch

Makes the game's shiny check (`kIsShiny`, code.bin `0x00168F48` in both AS and OR v1.4)
always return 1, as a Luma3DS `code.ips`. The addresses come from
[`include/oras_mappings.h`](../../include/oras_mappings.h); the 8 patched bytes
(`mov r0, #1; bx lr`) are written in `make_ips.c`. Nothing of the game is in this folder or in
what it builds.

## Build

```sh
cc -std=c99 -I../../include -o make_ips make_ips.c
./make_ips
```

This writes `out/000400000011C500/code.ips` (Alpha Sapphire) and
`out/000400000011C400/code.ips` (Omega Ruby).

## Install

1. Copy the folder for your game to `sd:/luma/titles/` (for example
   `sd:/luma/titles/000400000011C500/code.ips`).
2. Hold SELECT while powering on to open the Luma3DS configuration, and turn on
   **Enable game patching**.
3. Start the game. The patch is made for the v1.4 update: on another version it patches the
   wrong code.

To remove it, delete `code.ips`.

## Caveats

- Not tested on hardware or in an emulator. `kIsShiny` is STATIC_VERIFIED in the eonRS Atlas (its
  code computes the shiny test), but the callers are not all known.
- Code that re-rolls a Pokémon until it is *not* shiny (shiny-locked encounters) may loop
  forever with this patch. Save before trying it.
- Luma3DS patches only code.bin. Functions in a CRO (`DllBattle`, `DllField`, …) need a runtime
  patcher that adds the module's load base to the offset in the header.
