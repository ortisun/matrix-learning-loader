use super::*;
use terminal_protocol::{encode_input, encode_output};
use tokio::net::UnixListener;
use tokio_tungstenite::{
    connect_async,
    tungstenite::{
        Message as ClientMessage, client::IntoClientRequest, handshake::client::Request,
    },
};

const ORIGIN: &str = "https://study.example.test";
const SAMPLE_AUTH: &str = r#"{"type":"authenticate","ticket":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","resume":null}"#;
const ATTACHED: &str = r#"{"type":"attached","connection_id":"b6fdebc9-df0d-4d00-86dd-a0c6120e1c3d","terminal_generation":"29d29834-4aae-4add-9137-d84be499b847","attempt_expires_at":"2030-01-01T00:00:00Z"}"#;

struct Fixture {
    _directory: tempfile::TempDir,
    broker: UnixListener,
    address: SocketAddr,
    sockets: Arc<Semaphore>,
    shutdown: tokio::sync::watch::Sender<bool>,
    service: tokio::task::JoinHandle<()>,
}

impl Fixture {
    async fn launch() -> Self {
        let directory = tempfile::Builder::new()
            .prefix("mat-ws-")
            .tempdir()
            .unwrap();
        let broker_path = directory.path().join("b");
        let broker = UnixListener::bind(&broker_path).unwrap();
        let (peer, _paired_peer) = UnixStream::pair().unwrap();
        let (shutdown, shutdown_requested) = tokio::sync::watch::channel(false);
        let sockets = Arc::new(Semaphore::new(4));
        let gateway = Gateway {
            origin: HeaderValue::from_static(ORIGIN),
            broker_path: Arc::new(broker_path),
            broker_uid: peer.peer_cred().unwrap().uid(),
            sockets: sockets.clone(),
            metrics: TerminalMetrics::default(),
            shutdown: shutdown_requested,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let app = Router::new()
            .route(WEBSOCKET_PATH, get(upgrade))
            .with_state(gateway);
        let service = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            _directory: directory,
            broker,
            address,
            sockets,
            shutdown,
            service,
        }
    }

    fn request(&self, path: &str) -> Request {
        let mut request = format!("ws://{}{}", self.address, path)
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert(header::ORIGIN, HeaderValue::from_static(ORIGIN));
        request.headers_mut().insert(
            header::SEC_WEBSOCKET_PROTOCOL,
            HeaderValue::from_static(SUBPROTOCOL),
        );
        request
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.service.abort();
    }
}

#[tokio::test]
async fn denies_cross_origin_queries_and_missing_protocol_before_contacting_broker() {
    let fixture = Fixture::launch().await;
    let mut cross_origin = fixture.request(WEBSOCKET_PATH);
    cross_origin.headers_mut().insert(
        header::ORIGIN,
        HeaderValue::from_static("https://study.example.test.evil.test"),
    );
    let mut duplicate = fixture.request(WEBSOCKET_PATH);
    duplicate
        .headers_mut()
        .append(header::ORIGIN, HeaderValue::from_static(ORIGIN));
    let mut no_protocol = fixture.request(WEBSOCKET_PATH);
    no_protocol
        .headers_mut()
        .remove(header::SEC_WEBSOCKET_PROTOCOL);
    let with_query = fixture.request("/lab-terminal/ws?scope=test");
    for (request, status) in [
        (cross_origin, StatusCode::FORBIDDEN),
        (duplicate, StatusCode::FORBIDDEN),
        (no_protocol, StatusCode::BAD_REQUEST),
        (with_query, StatusCode::BAD_REQUEST),
    ] {
        use tokio_tungstenite::tungstenite::Error;
        let Err(Error::Http(response)) = connect_async(request).await else {
            panic!("expected the terminal upgrade to be rejected");
        };
        assert_eq!(response.status(), status);
        assert_eq!(
            response.headers()[header::CACHE_CONTROL],
            "private, no-store"
        );
    }
    assert!(
        timeout(Duration::from_millis(20), fixture.broker.accept())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn forwards_only_typed_frames_after_broker_attachment() {
    let fixture = Fixture::launch().await;
    let (mut browser, headers) = connect_async(fixture.request(WEBSOCKET_PATH))
        .await
        .unwrap();
    assert_eq!(
        headers.headers()[header::SEC_WEBSOCKET_PROTOCOL],
        SUBPROTOCOL
    );
    browser
        .send(ClientMessage::Text(SAMPLE_AUTH.into()))
        .await
        .unwrap();
    let (mut broker, _) = timeout(CONNECT_TIMEOUT, fixture.broker.accept())
        .await
        .unwrap()
        .unwrap();
    assert!(
        read_packet(&mut broker).await.unwrap()
            == Some(Packet::Text(SAMPLE_AUTH.as_bytes().to_vec()))
    );
    write_packet(&mut broker, &Packet::Text(ATTACHED.as_bytes().to_vec()))
        .await
        .unwrap();
    assert_eq!(
        browser.next().await.unwrap().unwrap().into_text().unwrap(),
        ATTACHED
    );

    let input = encode_input(b"printf marker").unwrap();
    browser
        .send(ClientMessage::Binary(input.clone().into()))
        .await
        .unwrap();
    assert!(read_packet(&mut broker).await.unwrap() == Some(Packet::Binary(input)));

    let generation = uuid::Uuid::parse_str("29d29834-4aae-4add-9137-d84be499b847").unwrap();
    let output = encode_output(generation, 0, b"marker").unwrap();
    write_packet(&mut broker, &Packet::Binary(output.clone()))
        .await
        .unwrap();
    assert_eq!(browser.next().await.unwrap().unwrap().into_data(), output);

    browser
        .send(ClientMessage::Text(SAMPLE_AUTH.into()))
        .await
        .unwrap();
    let ClientMessage::Close(Some(frame)) = browser.next().await.unwrap().unwrap() else {
        panic!("duplicate authentication should close the websocket");
    };
    assert_eq!(u16::from(frame.code), 1008);
    assert!(read_packet(&mut broker).await.unwrap().is_none());
}

#[tokio::test]
async fn shutdown_releases_an_attached_upgraded_socket() {
    let fixture = Fixture::launch().await;
    let (mut browser, _) = connect_async(fixture.request(WEBSOCKET_PATH))
        .await
        .unwrap();
    browser
        .send(ClientMessage::Text(SAMPLE_AUTH.into()))
        .await
        .unwrap();
    let (mut broker, _) = timeout(CONNECT_TIMEOUT, fixture.broker.accept())
        .await
        .unwrap()
        .unwrap();
    assert!(read_packet(&mut broker).await.unwrap().is_some());
    write_packet(&mut broker, &Packet::Text(ATTACHED.as_bytes().to_vec()))
        .await
        .unwrap();
    assert!(browser.next().await.unwrap().unwrap().is_text());

    fixture.shutdown.send_replace(true);

    drain_sockets(fixture.sockets.clone(), 4).await;
    assert_eq!(fixture.sockets.available_permits(), 4);

    let browser_ended = timeout(CLOSE_TIMEOUT, browser.next()).await.unwrap();
    assert!(matches!(
        browser_ended,
        None | Some(Ok(ClientMessage::Close(_))) | Some(Err(_))
    ));
    assert!(
        timeout(CLOSE_TIMEOUT, read_packet(&mut broker))
            .await
            .unwrap()
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn shutdown_cancels_a_socket_waiting_for_authentication() {
    let fixture = Fixture::launch().await;
    let (mut browser, _) = connect_async(fixture.request(WEBSOCKET_PATH))
        .await
        .unwrap();

    fixture.shutdown.send_replace(true);

    timeout(CLOSE_TIMEOUT, drain_sockets(fixture.sockets.clone(), 4))
        .await
        .unwrap();
    assert_eq!(fixture.sockets.available_permits(), 4);
    assert!(
        timeout(Duration::from_millis(20), fixture.broker.accept())
            .await
            .is_err()
    );
    let browser_ended = timeout(CLOSE_TIMEOUT, browser.next()).await.unwrap();
    assert!(matches!(
        browser_ended,
        None | Some(Ok(ClientMessage::Close(_))) | Some(Err(_))
    ));
}

#[test]
fn close_reasons_have_bounded_attach_and_transport_outcomes() {
    assert!(matches!(
        attach_outcome(CloseReason::AuthorizationFailed),
        TerminalOutcome::Denied
    ));
    assert!(matches!(
        attach_outcome(CloseReason::AttemptExpired),
        TerminalOutcome::Expired
    ));
    assert!(matches!(
        attach_outcome(CloseReason::ShellExited),
        TerminalOutcome::Unavailable
    ));
    assert!(matches!(
        transport_outcome(CloseReason::ShellExited),
        TerminalOutcome::ShellExited
    ));
    assert!(matches!(
        transport_outcome(CloseReason::InvalidFrame),
        TerminalOutcome::Invalid
    ));
}
