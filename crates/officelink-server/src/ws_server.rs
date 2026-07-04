use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use base64::Engine as _;
use officelink_core::{ObjectId, Workspace};

use crate::protocol::{ServerMessage, PROTOCOL_VERSION};
use crate::ServerError;

/// Default port for update notifications to the Word add-in.
pub const DEFAULT_WS_PORT: u16 = 17818;

/// Per-connection TLS acceptor, threaded through the accept loop. `()` when the
/// `word-ws-tls` feature is off so the plain path compiles unchanged.
#[cfg(feature = "word-ws-tls")]
type OptAcceptor = Option<Arc<rustls::ServerConfig>>;
#[cfg(not(feature = "word-ws-tls"))]
type OptAcceptor = ();

/// WebSocket server that pushes object updates to connected Word add-in
/// taskpanes. Runs on plain `std::thread`s — no async runtime is imposed on
/// the host app. Binds 127.0.0.1 only.
pub struct NotifyServer {
    stop: Arc<AtomicBool>,
    accept_thread: Option<JoinHandle<()>>,
    port: u16,
    shared: Arc<Shared>,
}

/// Cheap, clonable, `Send + Sync` handle for broadcasting updates; obtain via
/// [`NotifyServer::handle`] and hand it to whatever part of the app performs
/// saves.
#[derive(Clone)]
pub struct NotifyHandle {
    shared: Arc<Shared>,
}

/// PEM-encoded certificate and private key for the wss:// push channel.
///
/// In the dev flow these come from `office-addin-dev-certs` (the same cert the
/// taskpane is served with), so the browser already trusts them. The key may
/// be PKCS#1, PKCS#8, or SEC1 — rustls accepts any.
#[cfg(feature = "word-ws-tls")]
pub struct TlsConfig {
    cert_pem: Vec<u8>,
    key_pem: Vec<u8>,
}

#[cfg(feature = "word-ws-tls")]
impl TlsConfig {
    pub fn from_pem(cert_pem: impl Into<Vec<u8>>, key_pem: impl Into<Vec<u8>>) -> Self {
        Self {
            cert_pem: cert_pem.into(),
            key_pem: key_pem.into(),
        }
    }
}

struct Shared {
    clients: Mutex<Vec<mpsc::Sender<String>>>,
}

impl Shared {
    /// Sends to every live client, pruning dead ones. Returns the number of
    /// clients that received the message.
    fn broadcast(&self, msg: &str) -> usize {
        let mut clients = self.clients.lock().expect("clients mutex");
        clients.retain(|tx| tx.send(msg.to_string()).is_ok());
        clients.len()
    }
}

impl NotifyServer {
    /// Binds 127.0.0.1 on `port` (default [`DEFAULT_WS_PORT`], `Some(0)` for
    /// ephemeral) and starts accepting **plain `ws://`** add-in connections.
    pub fn start(port: Option<u16>) -> Result<NotifyServer, ServerError> {
        #[cfg(feature = "word-ws-tls")]
        let acceptor: OptAcceptor = None;
        #[cfg(not(feature = "word-ws-tls"))]
        let acceptor: OptAcceptor = ();
        Self::start_inner(port, acceptor)
    }

    /// Like [`start`](Self::start) but serves **`wss://`** using `tls`. Required
    /// on macOS, where WKWebView refuses a plain ws:// connection from the
    /// add-in's https taskpane (mixed active content).
    #[cfg(feature = "word-ws-tls")]
    pub fn start_tls(port: Option<u16>, tls: &TlsConfig) -> Result<NotifyServer, ServerError> {
        let config = build_server_config(&tls.cert_pem, &tls.key_pem)?;
        Self::start_inner(port, Some(config))
    }

    fn start_inner(port: Option<u16>, acceptor: OptAcceptor) -> Result<NotifyServer, ServerError> {
        let port = port.unwrap_or(DEFAULT_WS_PORT);
        let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| ServerError::Bind {
            port,
            message: e.to_string(),
        })?;
        let actual_port = listener.local_addr()?.port();
        // Non-blocking accept so shutdown() can interrupt the loop.
        listener.set_nonblocking(true)?;

        let stop = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Shared {
            clients: Mutex::new(Vec::new()),
        });

        let accept_thread = {
            let stop = Arc::clone(&stop);
            let shared = Arc::clone(&shared);
            std::thread::Builder::new()
                .name("officelink-ws-accept".into())
                .spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        match listener.accept() {
                            Ok((stream, _)) => {
                                spawn_serving(stream, &acceptor, Arc::clone(&shared));
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                std::thread::sleep(Duration::from_millis(50));
                            }
                            Err(_) => break,
                        }
                    }
                })?
        };

        Ok(NotifyServer {
            stop,
            accept_thread: Some(accept_thread),
            port: actual_port,
            shared,
        })
    }

    /// The port actually bound (useful with `Some(0)`).
    pub fn local_port(&self) -> u16 {
        self.port
    }

    pub fn handle(&self) -> NotifyHandle {
        NotifyHandle {
            shared: Arc::clone(&self.shared),
        }
    }

    /// Stops accepting connections and disconnects all clients.
    pub fn shutdown(mut self) {
        self.stop_impl();
    }

    fn stop_impl(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.accept_thread.take() {
            let _ = t.join();
        }
        // Dropping the senders makes every per-client writer thread exit and
        // close its socket.
        self.shared.clients.lock().expect("clients mutex").clear();
    }
}

impl Drop for NotifyServer {
    fn drop(&mut self) {
        self.stop_impl();
    }
}

/// Hands the accepted socket to a per-client thread, wrapping it in TLS first
/// when a rustls config is configured. The TLS handshake runs inside the
/// per-client thread (driven by tungstenite's first read), so a slow or bogus
/// handshake never stalls the accept loop.
#[cfg_attr(not(feature = "word-ws-tls"), allow(unused_variables))]
fn spawn_serving(tcp: TcpStream, acceptor: &OptAcceptor, shared: Arc<Shared>) {
    #[cfg(feature = "word-ws-tls")]
    if let Some(config) = acceptor {
        let config = Arc::clone(config);
        std::thread::spawn(move || {
            let _ = tcp.set_nonblocking(false);
            if let Ok(conn) = rustls::ServerConnection::new(config) {
                serve_client(rustls::StreamOwned::new(conn, tcp), &shared);
            }
        });
        return;
    }
    std::thread::spawn(move || {
        let _ = tcp.set_nonblocking(false);
        serve_client(tcp, &shared);
    });
}

#[cfg(feature = "word-ws-tls")]
fn build_server_config(
    cert_pem: &[u8],
    key_pem: &[u8],
) -> Result<Arc<rustls::ServerConfig>, ServerError> {
    let certs = rustls_pemfile::certs(&mut std::io::BufReader::new(cert_pem))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| ServerError::Tls(format!("reading certificate: {e}")))?;
    if certs.is_empty() {
        return Err(ServerError::Tls("no certificate found in PEM".into()));
    }
    let key = rustls_pemfile::private_key(&mut std::io::BufReader::new(key_pem))
        .map_err(|e| ServerError::Tls(format!("reading private key: {e}")))?
        .ok_or_else(|| ServerError::Tls("no private key found in PEM".into()))?;

    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| ServerError::Tls(e.to_string()))?
    .with_no_client_auth()
    .with_single_cert(certs, key)
    .map_err(|e| ServerError::Tls(e.to_string()))?;

    Ok(Arc::new(config))
}

fn serve_client<S: std::io::Read + std::io::Write>(stream: S, shared: &Shared) {
    let Ok(mut socket) = tungstenite::accept(stream) else {
        return;
    };

    let hello = ServerMessage::Hello {
        server: "officelink".into(),
        version: PROTOCOL_VERSION,
    };
    let hello = serde_json::to_string(&hello).expect("hello serializes");
    if socket.send(tungstenite::Message::text(hello)).is_err() {
        return;
    }

    let (tx, rx) = mpsc::channel::<String>();
    shared.clients.lock().expect("clients mutex").push(tx);

    // The add-in never sends application messages, so this thread only
    // forwards broadcasts; a dead connection is detected on write failure.
    while let Ok(msg) = rx.recv() {
        if socket.send(tungstenite::Message::text(msg)).is_err() {
            break;
        }
    }
    let _ = socket.close(None);
}

impl NotifyHandle {
    /// Pushes an `updated` message (including the PNG as base64) for `id` to
    /// all connected taskpanes. Returns how many clients were notified.
    pub fn notify_updated(&self, ws: &Workspace, id: &ObjectId) -> Result<usize, ServerError> {
        let info = ws
            .info(id)
            .ok_or_else(|| officelink_core::Error::NotFound(id.to_string()))?;
        let png = std::fs::read(ws.render_path(id))?;

        let msg = ServerMessage::Updated {
            object_id: id.to_string(),
            seq: info.seq,
            url: ws.image_url(id),
            width_px: info.width_px,
            height_px: info.height_px,
            base64: base64::engine::general_purpose::STANDARD.encode(&png),
        };
        let json =
            serde_json::to_string(&msg).map_err(|e| ServerError::WebSocket(e.to_string()))?;
        Ok(self.shared.broadcast(&json))
    }
}
