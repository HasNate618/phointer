//! phointerd — WS server that turns phone events into uinput input.

mod inputdev;
mod keys;
mod tpdev;

use std::sync::atomic::Ordering;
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
        /// phone screen aspect ratio (width/height); the virtual touchpad keeps
        /// it so both axes have equal sensitivity
        #[serde(default)]
        aspect: Option<f32>,
    },
    Key { k: String, s: u8 },
    Text { s: String },
    /// phone rotated: new screen aspect (width/height). The virtual pad keeps
    /// its physical size; only its aspect changes, so no reconnect is needed.
    Aspect { v: f32 },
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

/// Decrements the client count on every exit path (including `?` errors) and
/// tears down the virtual devices when the last client leaves, releasing any
/// keys or contacts that were still held.
struct ClientGuard {
    state: Arc<State>,
    addr: std::net::SocketAddr,
}

impl Drop for ClientGuard {
    fn drop(&mut self) {
        let n = self.state.clients.fetch_sub(1, Ordering::SeqCst) - 1;
        if n == 0 {
            let mut guard = self.state.dev.lock().unwrap();
            let had_dev = if let Some(mut dev) = guard.take() {
                let _ = dev.send_contacts(&[]);
                true
            } else {
                false
            };
            drop(guard);
            if had_dev {
                notify("Phointer", "disconnected");
            }
        }
        log::info!("{}: disconnected", self.addr);
    }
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
    let token = std::env::var("PHOINTER_TOKEN")
        .ok()
        .filter(|t| !t.is_empty());
    let bind: std::net::IpAddr = std::env::var("PHOINTER_BIND")
        .ok()
        .and_then(|b| b.parse().ok())
        .unwrap_or(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED));

    let state = Arc::new(State {
        dev: Mutex::new(None),
        clients: Default::default(),
    });

    let listener = TcpListener::bind((bind, port)).await?;
    log::info!("phointerd listening on {bind}:{port} (token auth: {})", token.is_some());

    loop {
        match listener.accept().await {
            Ok((stream, addr)) => {
                let state = state.clone();
                let token = token.clone();
                tokio::spawn(async move {
                    if let Err(e) = handle(stream, addr, state, token).await {
                        log::warn!("{addr}: {e}");
                    }
                });
            }
            Err(e) => {
                log::warn!("accept failed: {e}");
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
        }
    }
}

async fn handle(
    stream: TcpStream,
    addr: std::net::SocketAddr,
    state: Arc<State>,
    token: Option<String>,
) -> anyhow::Result<()> {
    let ws = accept_async(stream).await?;
    let (mut sink, mut stream) = ws.split();

    // auth: first message must be hello; when a token is configured the
    // client must supply exactly that token (omitting it is not accepted)
    let first = match stream.next().await {
        Some(Ok(m)) => m,
        _ => return Ok(()),
    };
    let hello: Msg = serde_json::from_str(&first.to_string())?;
    let Msg::Hello { token: got, sens, aspect } = hello else {
        let _ = sink
            .send(Message::Text(serde_json::to_string(&Msg::Error {
                msg: "expected hello".into(),
            })?))
            .await;
        return Ok(());
    };
    let authorized = match &token {
        None => true,
        Some(want) => got.as_deref() == Some(want.as_str()),
    };
    if !authorized {
        log::warn!("{addr}: auth failed");
        let _ = sink
            .send(Message::Text(serde_json::to_string(&Msg::Error {
                msg: "auth".into(),
            })?))
            .await;
        return Ok(());
    }

    // single-client model: one phone drives the virtual devices at a time, so
    // slot/key state can never be interleaved and the speed only changes
    // between sessions
    if state
        .clients
        .compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        let _ = sink
            .send(Message::Text(serde_json::to_string(&Msg::Error {
                msg: "busy".into(),
            })?))
            .await;
        return Ok(());
    }
    let _guard = ClientGuard {
        state: state.clone(),
        addr,
    };

    {
        let mut guard = state.dev.lock().unwrap();
        let aspect = aspect.unwrap_or(16.0 / 9.0);
        *guard = Some(InputDevice::new((aspect * 1000.0) as i32, 1000, sens.unwrap_or(1.0))?);
    }
    notify("Phointer", &format!("connected from {addr}"));
    let _ = sink
        .send(Message::Text(serde_json::to_string(&Msg::Ready)?))
        .await;
    log::info!("{addr}: connected");

    while let Some(msg) = stream.next().await {
        let msg = msg?;
        let text = match msg {
            Message::Text(t) => t,
            Message::Close(_) => break,
            _ => continue,
        };
        let m: Msg = match serde_json::from_str(&text) {
            Ok(m) => m,
            Err(e) => {
                log::warn!("{addr}: bad frame: {e}");
                continue;
            }
        };
        if let Msg::Ping = m {
            let _ = sink
                .send(Message::Text(serde_json::to_string(&Msg::Pong)?))
                .await;
            continue;
        }
        {
            let mut guard = state.dev.lock().unwrap();
            let dev = guard.as_mut().context("device missing")?;
            match m {
                Msg::Mt { c } => dev.send_contacts(&c)?,
                Msg::Aspect { v } => {
                    if v > 0.0 {
                        dev.set_aspect(v)?;
                    }
                }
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

    Ok(())
}
