//! phointerd — WS server that turns phone events into uinput input.

mod inputdev;
mod keys;
mod tpdev;

use std::sync::{Arc, Mutex};

use anyhow::Context;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{accept_async, tungstenite::Message};

use inputdev::InputDevice;
use uinput::event::keyboard::Key;

#[derive(Deserialize, Serialize)]
#[serde(tag = "t", rename_all = "lowercase")]
enum Msg {
    Hello {
        token: Option<String>,
        /// touchpad speed multiplier (1.0 = laptop-sized virtual touchpad)
        #[serde(default)]
        sens: Option<f32>,
    },
    Key { k: String, s: u8 },
    Text { s: String },
    /// raw multi-touch contacts: (slot, normalised x, normalised y)
    Mt { c: Vec<(u32, f32, f32)> },
    Ping,
    Pong,
    Error { msg: String },
    Ready,
    #[serde(other)]
    Unknown,
}

struct State {
    dev: Mutex<Option<InputDevice>>,
    clients: std::sync::atomic::AtomicUsize,
}

fn notify(title: &str, body: &str) {
    let _ = std::process::Command::new("notify-send")
        .arg(title)
        .arg(body)
        .status();
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    env_logger::init();
    let port: u16 = std::env::var("PHOINTER_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8765);
    let token = std::env::var("PHOINTER_TOKEN").ok();

    let state = Arc::new(State {
        dev: Mutex::new(None),
        clients: Default::default(),
    });

    let listener = TcpListener::bind(("0.0.0.0", port)).await?;
    log::info!("phointerd listening on :{port} (token auth: {})", token.is_some());

    while let Ok((stream, addr)) = listener.accept().await {
        let state = state.clone();
        let token = token.clone();
        tokio::spawn(async move {
            if let Err(e) = handle(stream, addr, state, token).await {
                log::warn!("{addr}: {e}");
            }
        });
    }
    Ok(())
}

async fn handle(
    stream: TcpStream,
    addr: std::net::SocketAddr,
    state: Arc<State>,
    token: Option<String>,
) -> anyhow::Result<()> {
    let ws = accept_async(stream).await?;
    let (mut sink, mut stream) = ws.split();

    // auth: first message must be hello with matching token (if configured)
    let first = match stream.next().await {
        Some(Ok(m)) => m,
        _ => return Ok(()),
    };
    let hello: Msg = serde_json::from_str(&first.to_string())?;
    let Msg::Hello { token: got, sens } = hello else {
        let _ = sink.send(Message::Text(
            serde_json::to_string(&Msg::Error { msg: "expected hello".into() })?,
        )).await;
        return Ok(());
    };
    if let (Some(want), Some(got)) = (&token, &got) {
        if want != got {
            let _ = sink.send(Message::Text(
                serde_json::to_string(&Msg::Error { msg: "auth".into() })?,
            )).await;
            return Ok(());
        }
    }

    // create the virtual device on first client, or recreate when the
    // requested speed changed
    let n = state.clients.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    let want_sens = sens;
    {
        let mut guard = state.dev.lock().unwrap();
        // None => keep the running device's speed (or default 1.0 if none)
        let want = match (want_sens, guard.as_ref()) {
            (Some(s), _) => Some(s),
            (None, Some(d)) => Some(d.sens),
            (None, None) => None,
        };
        let needs_new = match guard.as_ref() {
            None => true,
            Some(d) => matches!(want, Some(w) if (d.sens - w.clamp(0.2, 4.0)).abs() > 0.001),
        };
        if needs_new {
            *guard = Some(InputDevice::new(want.unwrap_or(1.0))?);
        }
    }
    if n == 1 {
        notify("Phointer", &format!("connected from {addr}"));
    }
    let _ = sink.send(Message::Text(
        serde_json::to_string(&Msg::Ready)?,
    )).await;
    log::info!("{addr}: connected");

    while let Some(msg) = stream.next().await {
        let msg = msg?;
        let text = match msg {
            Message::Text(t) => t,
            Message::Close(_) => break,
            _ => continue,
        };
        let m: Msg = serde_json::from_str(&text)?;
        if let Msg::Ping = m {
            let _ = sink.send(Message::Text(
                serde_json::to_string(&Msg::Pong)?,
            )).await;
            continue;
        }
        {
            let mut guard = state.dev.lock().unwrap();
            let dev = guard.as_mut().context("device missing")?;
            match m {
                Msg::Mt { c } => dev.send_contacts(&c)?,
                Msg::Key { k, s } => {
                    if let Some((code, shift)) = keys::lookup(&k) {
                        if shift {
                            dev.key(Key::LeftShift, s == 1)?;
                        }
                        dev.key(code, s != 0)?;
                        if shift {
                            dev.key(Key::LeftShift, false)?;
                        }
                    }
                }
                Msg::Text { s } => {
                    for c in s.chars() {
                        if let Some((code, shift)) = keys::char_to_key(c) {
                            if shift {
                                dev.key(Key::LeftShift, true)?;
                            }
                            dev.key(code, true)?;
                            dev.key(code, false)?;
                            if shift {
                                dev.key(Key::LeftShift, false)?;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    let n = state.clients.fetch_sub(1, std::sync::atomic::Ordering::SeqCst) - 1;
    if n == 0 {
        *state.dev.lock().unwrap() = None;
        notify("Phointer", "disconnected");
    }
    log::info!("{addr}: disconnected");
    Ok(())
}