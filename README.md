# Phointer

Use your Android phone as a touchpad + keyboard for your desktop over LAN/Tailscale.

- **daemon/** — `phointerd`, Rust WS server that injects events via `/dev/uinput`
- **android/** — Kotlin app: black touchpad surface, center line splits left/right
  mouse buttons, subtle keyboard icon toggles the soft keyboard
- **PROTOCOL.md** — wire format
- **PLAN.md** — design + milestones

## Desktop (NixOS)

```nix
# flake input
phointer.url = "github:espejo/phointer";

services.phointer = {
  enable = true;
  port = 8765;
  token = "changeme";
};
```

Or dev: `nix develop` then `cargo run` in `daemon/`.

## Phone

Open `android/` in Android Studio (or `gradle build`). Server URL defaults to
`ws://<desktop-tailscale-ip>:8765`; set it in-app via the gear icon (top-left),
stored in SharedPreferences key `server`. Tap left/right half to click, drag to
move, keyboard icon (top-right) to type.

### Build the APK with Nix

```sh
nix build --impure .#phointer-apk   # -> result/apk/app-debug.apk
```

`--impure` is required: the gradle dependency cache is a store path hardcoded in
`flake.nix` (`gradleCache`), seeded once from a dev-shell gradle home. To refresh
after dependency changes:

```sh
nix develop -c 'cd android && GRADLE_USER_HOME=/tmp/gh-test gradle :app:assembleDebug --no-daemon'
nix-store --add-root /nix/store/$(nix eval --raw ... ) # or just re-copy and update the path
```

Simplest: `cp -r /tmp/gh-test <store-path>` via `nix copy`/`nix-store`, then point
`gradleCache.paths` at it.

## Smoke test

```sh
cd daemon && cargo run --example smoke
```