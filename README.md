# Phointer

Use your Android phone as a touchpad + keyboard for your desktop over LAN/Tailscale.

- **desktop/** — self-contained flake + `daemon/` (Rust `phointerd`, WS server
  injecting events via `/dev/uinput`) + NixOS module
- **android/** — Kotlin app: black full-screen touchpad surface, subtle
  keyboard icon toggles the soft keyboard, gear opens settings
- **PROTOCOL.md** — wire format

## Desktop (NixOS)

```nix
# flake input: local project desktop-side subflake (no android/rust tooling
# pulled into the system lock; follows the host nixpkgs)
phointer = {
  url = "git+file:///home/nate/Projects/phointer?dir=desktop";
  inputs.nixpkgs.follows = "nixpkgs";
};
# add `phointer.nixosModules.phointer` to a host's modules and pass
# `phointer.packages.x86_64-linux.phointerd` as `phointerd` via specialArgs
services.phointer = {
  enable = true;
  package = phointerd;
  port = 8765;
  # token = "changeme";
};
```

GitHub equivalent: `github:HasNate618/phointer?dir=desktop`.
This installs `phointerd` as a systemd **user** service (so `notify-send`
reaches the desktop session and `/dev/uinput` is available via logind's ACL).

Or dev: `nix develop` at the repo root, then `cargo run` in `desktop/daemon/`.
The root flake is project-scoped tooling (Rust + Android SDK + APK build).

## Phone

Install the APK from the [latest release](https://github.com/HasNate618/phointer/releases)
(or build with Nix below).

On first launch the settings panel opens; enter your desktop address
(`ws://<desktop-ip>:8765`, saved in SharedPreferences key `server`). The speed
slider adjusts the virtual touchpad's size. It behaves like a normal touchpad:
drag to move, tap to click, 2-finger scroll, 3/4-finger gestures come from your
desktop's touchpad setup. The keyboard icon (top-right) toggles the soft keyboard.

### Build the APK with Nix

```sh
nix build .#phointer-apk   # -> result/apk/app-debug.apk
```

The gradle dependency cache is fetched as a fixed-output derivation
(`gradleCache`, a `fetchurl` of the release asset `gradle-cache.tar.zst`),
so the build is reproducible and offlines gradle deps. When dependencies
change, regenerate `caches/modules-2` from a seeded gradle home, pack it as
`phointer-gradle-cache/caches/modules-2/...` in a `.tar.zst`, upload it as a
release asset and update `gradleCache` in `flake.nix`.

## Smoke test

```sh
cd desktop/daemon && cargo run --example smoke
```