//! Smoke test: connect + auth, tap (mt), type, ping.
//!
//! Env: `PHOINTER_URL` (default ws://127.0.0.1:8765), `PHOINTER_TOKEN`
//! (optional; must match the daemon's token when one is configured).

use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::{connect_async, tungstenite::Message};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let url = std::env::var("PHOINTER_URL").unwrap_or_else(|_| "ws://127.0.0.1:8765".into());
    let token = std::env::var("PHOINTER_TOKEN").ok();
    let (mut ws, _) = connect_async(url).await?;
    ws.send(Message::Text(
        serde_json::json!({"t":"hello","token":token,"sens":1.0}).to_string(),
    ))
    .await?;
    match ws.next().await {
        Some(Ok(Message::Text(t))) => println!("server: {t}"),
        other => anyhow::bail!("unexpected: {other:?}"),
    }
    // tap: one contact at the centre, then lift
    ws.send(Message::Text(
        serde_json::json!({"t":"mt","c":[[0,0.5,0.5]]}).to_string(),
    ))
    .await?;
    ws.send(Message::Text(
        serde_json::json!({"t":"mt","c":[]}).to_string(),
    ))
    .await?;
    ws.send(Message::Text(
        serde_json::json!({"t":"text","s":"hi"}).to_string(),
    ))
    .await?;
    ws.send(Message::Text(
        serde_json::json!({"t":"ping"}).to_string(),
    ))
    .await?;
    match ws.next().await {
        Some(Ok(Message::Text(t))) => println!("server: {t}"),
        other => anyhow::bail!("unexpected: {other:?}"),
    }
    ws.close(None).await?;
    println!("smoke ok");
    Ok(())
}
