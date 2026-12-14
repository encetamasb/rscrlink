use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use futures_util::{SinkExt, StreamExt, stream::BoxStream};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{net::TcpStream, time::timeout};
use tokio_tungstenite::{
    accept_hdr_async_with_config,
    tungstenite::{
        Message,
        handshake::server::{Request, Response},
        protocol::WebSocketConfig,
    },
};

pub const SERVICE: &str = "00001623-1212-efde-1623-785feabcd123";
pub const CHARACTERISTIC: &str = "00001624-1212-efde-1623-785feabcd123";

pub trait Hub {
    async fn discover(&mut self) -> Result<(String, i16)>;
    async fn connect(&mut self) -> Result<()>;
    async fn notifications(&self) -> Result<BoxStream<'static, Vec<u8>>>;
    async fn read(&self) -> Result<Vec<u8>>;
    async fn write(&self, bytes: &[u8], response: Option<bool>) -> Result<()>;
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

fn event(method: &str, params: Value) -> Message {
    Message::text(json!({"jsonrpc":"2.0","method":method,"params":params}).to_string())
}

#[derive(Default, PartialEq)]
enum State {
    #[default]
    Idle,
    Scanning,
    Found,
    Connected,
}

#[derive(Default)]
struct Session {
    state: State,
    updates: Option<BoxStream<'static, Vec<u8>>>,
}

impl Session {
    async fn call(&mut self, hub: &mut impl Hub, method: &str, p: &Value) -> Result<Value> {
        match method {
            "discover" => {
                ensure!(self.state == State::Idle, "Already scanning or connected");
                ensure!(
                    p["filters"][0]["services"][0] == SERVICE,
                    "Only LEGO BOOST is supported"
                );
                println!("Scanning for LEGO BOOST. Press the green button on the hub.");
                self.state = State::Scanning;
            }
            "connect" => {
                ensure!(
                    self.state == State::Found && p["peripheralId"] == 1,
                    "Unknown hub"
                );
                hub.connect().await?;
                self.state = State::Connected;
                println!("Connected to LEGO BOOST");
            }
            "startNotifications" | "read" | "write" => {
                ensure!(self.state == State::Connected, "No hub connected");
                ensure!(
                    p["serviceId"] == SERVICE && p["characteristicId"] == CHARACTERISTIC,
                    "Unknown characteristic"
                );
                match method {
                    "startNotifications" => {
                        if self.updates.is_none() {
                            self.updates = Some(hub.notifications().await?);
                            trace!("Notifications active");
                        }
                    }
                    "read" => {
                        let bytes = hub.read().await?;
                        trace!("Heartbeat result {bytes:02x?}");
                        return Ok(json!({"message": BASE64.encode(bytes), "encoding":"base64"}));
                    }
                    _ => {
                        ensure!(p["encoding"] == "base64", "Expected base64");
                        let bytes =
                            BASE64.decode(p["message"].as_str().context("Missing message")?)?;
                        trace!("TX {} {bytes:02x?}", crate::diagnostics::describe(&bytes));
                        hub.write(&bytes, p["withResponse"].as_bool()).await?;
                        trace!("Write completed");
                        return Ok(json!(bytes.len()));
                    }
                }
            }
            _ => bail!("Unsupported method"),
        }
        Ok(Value::Null)
    }

    async fn reply(&mut self, hub: &mut impl Hub, text: &str) -> Value {
        let Ok(req) = serde_json::from_str::<Value>(text) else {
            return error(&Value::Null, -32700, "Invalid JSON");
        };
        let id = &req["id"];
        let Some(method) = req["method"].as_str().filter(|_| req["jsonrpc"] == "2.0") else {
            return error(id, -32600, "Invalid request");
        };
        trace!("RPC {id} {method}");
        match timeout(
            Duration::from_secs(15),
            self.call(hub, method, &req["params"]),
        )
        .await
        {
            Ok(Ok(result)) => json!({"jsonrpc":"2.0","id":id,"result":result}),
            Ok(Err(err)) => error(id, -32000, &format!("{err:#}")),
            Err(_) => error(id, -32000, "Bluetooth operation timed out"),
        }
    }
}

pub async fn serve(stream: TcpStream, hub: &mut impl Hub) -> Result<()> {
    let config = WebSocketConfig::default()
        .max_message_size(Some(16384))
        .max_frame_size(Some(16384));
    let handshake = accept_hdr_async_with_config(
        stream,
        |req: &Request, response: Response| {
            let origin = req.headers().get("origin");
            if req.uri().path() != "/scratch/ble" || origin.is_some_and(|v| v != "tw-editor://.") {
                eprintln!("Rejected path {} or origin {origin:?}", req.uri().path());
                return Err(tokio_tungstenite::tungstenite::http::Response::builder()
                    .status(403)
                    .body(None)
                    .unwrap());
            }
            Ok(response)
        },
        Some(config),
    );
    let mut ws = timeout(Duration::from_secs(5), handshake).await??;
    trace!("WebSocket connected");
    let mut session = Session::default();
    loop {
        if session.state == State::Scanning {
            // Keep the scan alive across control frames, but cancel on socket close.
            let scan = timeout(Duration::from_secs(15), hub.discover());
            tokio::pin!(scan);
            let (name, rssi) = loop {
                tokio::select! {
                    result = &mut scan => break result.context("No BOOST hub found within 15 seconds")??,
                    msg = ws.next() => match msg.transpose()? {
                        Some(Message::Ping(_) | Message::Pong(_)) => continue,
                        None | Some(Message::Close(_)) => return Ok(()),
                        _ => bail!("Unexpected request during discovery"),
                    }
                }
            };
            trace!("Found BOOST rssi={rssi}");
            session.state = State::Found;
            let params = json!({"peripheralId":1, "name":name, "rssi":rssi});
            ws.send(event("didDiscoverPeripheral", params)).await?;
            continue;
        }

        let incoming = if let Some(updates) = &mut session.updates {
            tokio::select! {
                msg = ws.next() => msg,
                data = updates.next() => {
                    let bytes = data.context("Hub disconnected")?;
                    trace!("RX {} {bytes:02x?}", crate::diagnostics::describe(&bytes));
                    let params = json!({
                        "serviceId": SERVICE, "characteristicId": CHARACTERISTIC,
                        "message": BASE64.encode(bytes), "encoding": "base64"
                    });
                    ws.send(event("characteristicDidChange", params)).await?;
                    continue;
                }
            }
        } else {
            ws.next().await
        };
        match incoming.transpose()? {
            None | Some(Message::Close(_)) => return Ok(()),
            Some(Message::Text(text)) => {
                let reply = session.reply(hub, &text).await;
                ws.send(Message::text(reply.to_string())).await?;
                if let Some(err) = reply.get("error") {
                    ws.close(None).await?;
                    bail!("{}", err["message"]);
                }
            }
            _ => (),
        }
    }
}

#[cfg(test)]
mod tests;
