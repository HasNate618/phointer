//! Smoke test: connect, auth, move, click, type, ping.

use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::{connect_async, tungstenite::Message};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let (mut ws, _) = connect_async("ws://127.0.0.1:8765").await?;
    ws.send(Message::Text(
        serde_json::json!({"t":"hello","token":null}).to_string(),
    )).await?;
    match ws.next().await {
        Some(Ok(Message::Text(t))) => println!("server: {t}"),
        other => anyhow::bail!("unexpected: {other:?}"),
    }
    ws.send(Message::Text(
        serde_json::json!({"t":"pointer","x":5,"y":-3}).to_string(),
    )).await?;
    ws.send(Message::Text(
        serde_json::json!({"t":"click","b":"l"}).to_string(),
    )).await?;
    ws.send(Message::Text(
        serde_json::json!({"t":"click","b":"dl"}).to_string(),
    )).await?;
    ws.send(Message::Text(
        serde_json::json!({"t":"text","s":"hi"}).to_string(),
    )).await?;
    ws.send(Message::Text(
        serde_json::json!({"t":"ping"}).to_string(),
    )).await?;
    match ws.next().await {
        Some(Ok(Message::Text(t))) => println!("server: {t}"),
        other => anyhow::bail!("unexpected: {other:?}"),
    }
    println!("smoke ok");
    Ok(())
}