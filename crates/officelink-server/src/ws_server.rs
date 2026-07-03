use std::net::TcpListener;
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
    /// ephemeral) and starts accepting add-in connections.
    pub fn start(port: Option<u16>) -> Result<NotifyServer, ServerError> {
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
                                let shared = Arc::clone(&shared);
                                std::thread::spawn(move || serve_client(stream, &shared));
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

fn serve_client(stream: std::net::TcpStream, shared: &Shared) {
    let _ = stream.set_nonblocking(false);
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
