use std::sync::Arc;
use std::thread::JoinHandle;

use officelink_core::{ObjectId, Workspace};

use crate::ServerError;

/// Local HTTP server that makes object renders available at the
/// machine-independent URLs embedded in documents:
/// `http://127.0.0.1:<port>/o/<id>.png`.
///
/// Keep it running for the whole lifetime of the host app; Word and
/// LibreOffice fetch from it whenever a link is (re)resolved. Binds
/// 127.0.0.1 only — nothing is exposed to the network.
pub struct LinkServer {
    server: Arc<tiny_http::Server>,
    port: u16,
    thread: Option<JoinHandle<()>>,
}

impl LinkServer {
    /// Starts serving `<workspace>/renders` on `port`, defaulting to the
    /// workspace's configured `http_port`. Pass `Some(0)` for an ephemeral
    /// port (tests).
    pub fn start(workspace: &Workspace, port: Option<u16>) -> Result<Self, ServerError> {
        let port = port.unwrap_or(workspace.config().http_port);
        let renders_dir = workspace.renders_dir();

        let server =
            tiny_http::Server::http(("127.0.0.1", port)).map_err(|e| ServerError::Bind {
                port,
                message: e.to_string(),
            })?;
        let server = Arc::new(server);
        let actual_port = match server.server_addr() {
            tiny_http::ListenAddr::IP(addr) => addr.port(),
            #[cfg(unix)]
            tiny_http::ListenAddr::Unix(_) => unreachable!("bound to an IP address"),
        };

        let thread = {
            let server = Arc::clone(&server);
            std::thread::Builder::new()
                .name("officelink-http".into())
                .spawn(move || {
                    for request in server.incoming_requests() {
                        // Serving is best-effort; a failed response write only
                        // affects that one request.
                        let _ = respond(&renders_dir, request);
                    }
                })?
        };

        Ok(LinkServer {
            server,
            port: actual_port,
            thread: Some(thread),
        })
    }

    /// The port actually bound (useful with `Some(0)`).
    pub fn local_port(&self) -> u16 {
        self.port
    }

    /// Stops accepting requests and joins the serving thread.
    pub fn shutdown(mut self) {
        self.stop();
    }

    fn stop(&mut self) {
        self.server.unblock();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for LinkServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn respond(renders_dir: &std::path::Path, request: tiny_http::Request) -> std::io::Result<()> {
    use tiny_http::{Header, Method, Response};

    if !matches!(request.method(), Method::Get | Method::Head) {
        return request.respond(Response::empty(405));
    }

    let url = request.url().to_string();
    if url == "/health" {
        return request.respond(Response::from_string("ok"));
    }

    // Only /o/<valid-object-id>.png is served. ObjectId's strict charset
    // ([A-Za-z0-9_-]) doubles as path-traversal protection.
    let id = url
        .strip_prefix("/o/")
        .and_then(|rest| rest.strip_suffix(".png"))
        .and_then(|id| ObjectId::parse(id).ok());
    let Some(id) = id else {
        return request.respond(Response::empty(404));
    };

    match std::fs::read(renders_dir.join(format!("{id}.png"))) {
        Ok(bytes) => {
            let response = Response::from_data(bytes)
                .with_header(Header::from_bytes("Content-Type", "image/png").expect("static"))
                // Word/LO must re-fetch on every link update, never cache.
                .with_header(Header::from_bytes("Cache-Control", "no-cache").expect("static"));
            request.respond(response)
        }
        Err(_) => request.respond(Response::empty(404)),
    }
}
