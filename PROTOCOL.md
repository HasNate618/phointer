# Phointer protocol

Transport: WebSocket, JSON text frames (`ws://host:8765`).

Auth: the first frame must be `hello`. If the daemon runs with a token
(`PHOINTER_TOKEN`), the `hello` frame must carry exactly that `token`; a missing
or wrong token gets `{"t":"error","msg":"auth"}` and the connection is closed.
Only one client is served at a time (`{"t":"error","msg":"busy"}` otherwise).

All messages: `{"t": "<type>", ...}`

## Client -> daemon

| Message | Fields | Meaning |
|---|---|---|
| `hello` | `token?`, `sens?`, `aspect?` | First frame; auth + touchpad speed multiplier (0.2-4.0, default 1.0; scales the virtual touchpad's physical size) + phone screen aspect (width/height, default 16/9). |
| `aspect` | `v` | Phone rotated: new screen aspect (width/height). The daemon restates the virtual pad's physical aspect instead of reconnecting, so no connect/disconnect notifications fire. |
| `mt` | `c` | Raw multi-touch contacts: `[[slot, nx, ny], ...]` with `slot` 0-4 (stable per finger, from pointer id) and normalised `nx`/`ny` in 0..1. An empty list releases all fingers. |
| `key` | `k`, `s` | Named key; `s`: 1 down, 0 up, 2 repeat |
| `text` | `s` | IME text burst; daemon synthesizes key events (printable ASCII incl. shifted punctuation) |
| `ping` | — | Application keepalive; daemon replies `pong`. WS ping/pong frames are also handled. |

## Daemon -> client

| Message | Fields | Meaning |
|---|---|---|
| `ready` | — | Auth OK, virtual devices active |
| `error` | `msg` | Fatal; client should stop reconnecting (`auth`, `busy`, `expected hello`) |
| `pong` | — | Keepalive reply |

## Keepalive

The client sends WebSocket ping frames periodically (OkHttp `pingInterval`);
a missing pong closes the socket and the app reconnects. `ping`/`pong` app
messages work too.

## Key names (v1, US layout)

`a`-`z`, `0`-`9`, `enter`, `space`, `backspace`, `tab`, `esc`, `shift`, `ctrl`,
`alt`, `super`/`meta`, `up`, `down`, `left`, `right`, `f1`-`f12`.
`text` strings are mapped to keys+shift by the daemon.
