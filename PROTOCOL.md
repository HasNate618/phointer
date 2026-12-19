# Phointer protocol

Transport: WebSocket, JSON text frames. Auth: token passed as URL fragment on connect
(`ws://host:8765/#token=***`), sent by client as first message.

All messages: `{"t": "<type>", ...}`

## Client -> daemon

| Message | Fields | Meaning |
|---|---|---|
| `hello` | `token` | First frame; auth. Daemon closes with `{"t":"error","msg":"auth"}` on mismatch. |
| `pointer` | `x`, `y` | Relative pointer move (dx, dy), int, pixels |
| `click` | `b` | `l`/`r` press, `dl`/`dr` release |
| `scroll` | `d` | Scroll wheel ticks (positive = up) |
| `key` | `k`, `s` | Key name; `s`: 1 down, 0 up, 2 repeat |
| `text` | `s` | IME text burst; daemon synthesizes key events |
| `ping` | — | Keepalive; daemon replies `pong` |

## Daemon -> client

| Message | Fields | Meaning |
|---|---|---|
| `ready` | — | Auth OK, device active |
| `error` | `msg` | Fatal; client should stop reconnecting |
| `pong` | — | Keepalive reply |

## Key names (v1, US layout)

`a`-`z`, `0`-`9`, `enter`, `space`, `backspace`, `tab`, `esc`, `shift`, `ctrl`, `alt`,
`up`, `down`, `left`, `right`, `f1`-`f12`. `text` strings are mapped to keys+shift by the daemon.