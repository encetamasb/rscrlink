use super::*;
use futures_util::stream;
use tokio::net::TcpListener;
use tokio_tungstenite::{connect_async, tungstenite::client::IntoClientRequest};

#[derive(Default)]
struct MockHub {
    connected: bool,
}

impl Hub for MockHub {
    async fn discover(&mut self) -> Result<(String, i16)> {
        Ok(("Move Hub".into(), -54))
    }
    async fn connect(&mut self) -> Result<()> {
        self.connected = true;
        Ok(())
    }
    async fn notifications(&self) -> Result<BoxStream<'static, Vec<u8>>> {
        assert!(self.connected);
        Ok(stream::iter([vec![0, 255, 1]])
            .chain(stream::pending())
            .boxed())
    }
    async fn read(&self) -> Result<Vec<u8>> {
        Ok(vec![42])
    }
    async fn write(&self, bytes: &[u8], response: Option<bool>) -> Result<()> {
        assert_eq!(bytes, [5, 0, 1, 3, 5]);
        assert_eq!(response, None);
        Ok(())
    }
}

#[tokio::test]
async fn boost_roundtrip() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}/scratch/ble", listener.local_addr().unwrap());
    let server = async {
        let (socket, _) = listener.accept().await.unwrap();
        serve(socket, &mut MockHub::default()).await.unwrap();
    };
    let client = async {
        let mut req = url.into_client_request().unwrap();
        req.headers_mut()
            .insert("Origin", "tw-editor://.".parse().unwrap());
        let (mut ws, _) = connect_async(req).await.unwrap();
        let target = json!({"serviceId":SERVICE,"characteristicId":CHARACTERISTIC});
        let mut write = target.clone();
        write["encoding"] = json!("base64");
        write["message"] = json!("BQABAwU=");
        for (id,(method,params,result)) in [
            ("discover",json!({"filters":[{"services":[SERVICE],"manufacturerData":{"919":{"dataPrefix":[0,64],"mask":[0,255]}}}]}),Value::Null),
            ("connect",json!({"peripheralId":1}),Value::Null),
            ("startNotifications",target.clone(),Value::Null),
            ("write",write,json!(5)),
            ("read",target,json!({"message":"Kg==","encoding":"base64"})),
        ].into_iter().enumerate() {
            ws.send(Message::text(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}).to_string())).await.unwrap();
            let reply: Value = serde_json::from_slice(&ws.next().await.unwrap().unwrap().into_data()).unwrap();
            assert_eq!(reply,json!({"jsonrpc":"2.0","id":id,"result":result}));
            if id == 0 || id == 2 {
                let event: Value = serde_json::from_slice(&ws.next().await.unwrap().unwrap().into_data()).unwrap();
                if id == 0 {
                    assert_eq!(event["method"],"didDiscoverPeripheral");
                    assert_eq!(event["params"]["peripheralId"],1);
                } else {
                    assert_eq!(event["method"],"characteristicDidChange");
                    assert_eq!(event["params"]["message"],"AP8B");
                }
            }
        }
        ws.close(None).await.unwrap();
    };
    timeout(Duration::from_secs(5), async {
        tokio::join!(server, client)
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn reject_invalid_requests() {
    let mut hub = MockHub::default();
    let mut session = Session::default();
    for req in [
        "{",
        r#"{"jsonrpc":"2.0","id":0,"method":"connect","params":{"peripheralId":1}}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":"discover","params":{"filters":[]}}"#,
    ] {
        assert!(session.reply(&mut hub, req).await["error"].is_object());
    }
    assert!(!hub.connected);
}
