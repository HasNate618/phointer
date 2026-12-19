# Phointer — phone as desktop input device

Phone (Android) becomes a touchpad + keyboard for the desktop over LAN/Tailscale.

## Architecture

```
[Android app (Kotlin)] --WebSocket/JSON over Tailscale--> [phointerd] --/dev/uinput--> [virtual device] --> Hyprland
```

- **phointerd** (Rust, tokio): WS server on `ws://0.0.0.0:8765`, token auth via URL fragment
  (`ws://<desktop-tailscale-ip>:8765/#token=***`). Creates a uinput virtual mouse+keyboard on first
  client, destroys on last disconnect. Forwards events straight to `/dev/uinput` (no compositor
  round-trips). Sends a desktop notification (`notify-send`) on connect/disconnect.
- **phointer-android** (Kotlin): black fullscreen touchpad surface with a thin white vertical
  line splitting left/right mouse-button regions; subtle keyboard icon in the top corner opens
  the soft keyboard and forwards IME text/key events.

## Phone UI (v1)

- Fullscreen black surface.
- Thin white vertical line down the middle: tap left half = left click, right half = right click.
- 1-finger drag anywhere = relative pointer movement.
- Small subtle keyboard icon (top-right corner, ~24dp, 40% alpha) toggles the soft keyboard;
  typed text goes to the desktop as `text`/`key` events.

## Protocol

See `PROTOCOL.md`. WebSocket, JSON messages, 30s ping/pong keepalive.

## Power budget

| Concern | Design choice |
|---|---|
| Desktop CPU | Event-driven epoll (tokio), no polling; 30s WS keepalive only |
| Desktop idle | uinput device exists only while >=1 client connected |
| Phone radio | One persistent TCP conn, events pushed only on touch; plain WS (WireGuard does crypto) |
| Phone screen | Partial wake lock held only while connected; screen off -> socket idles |
| Event rate | Pointer moves throttled to ~125 Hz max |
| Target drain | <1%/hr phone idle-connected; daemon <0.5% CPU idle |

## NixOS integration

- `flake.nix` packages `phointerd`; `nix/module.nix` adds a systemd service + udev rule
  granting the service user `/dev/uinput` access.

## Milestones

1. M1 daemon skeleton: uinput device, WS server, token auth — verify with wscat
2. M2 protocol + NixOS service/udev; autostart
3. M3 Android touchpad: black surface, white line, gestures, WS client
4. M4 Android keyboard: icon toggle, key/text forwarding
5. M5 power polish: wake lock lifecycle, throttling, battery-test

## Risks

- uinput permissions -> udev rule + dedicated service user
- Keyboard layout mapping: fixed US keycode table v1, configurable later
- iOS later reuses the same protocol