use std::io::Write as _;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::ServerError;

const LO_REFRESH_PY: &str = include_str!("lo_refresh.py");

/// Default UNO socket port, matching the conventional
/// `soffice --accept="socket,host=localhost,port=2002;urp;"` setup.
pub const DEFAULT_UNO_PORT: u16 = 2002;

/// Outcome of [`LoRefresher::ensure_listener`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListenerStatus {
    /// A UNO listener is (now) reachable.
    Listening,
    /// `soffice` was spawned with `--accept=...`; the listener came up.
    Started,
    /// LibreOffice appears to be running *without* a UNO listener: spawning
    /// another `soffice` just forwards to the existing instance and the
    /// `--accept` flag is ignored. Ask the user to restart LibreOffice (or
    /// let the app launch it before the user does).
    RunningWithoutListener,
}

/// Pushes link refreshes into a running LibreOffice via its UNO socket
/// bridge, by spawning LibreOffice's own bundled Python (which ships the
/// `uno` module) with an embedded script. No LO extension install needed.
#[derive(Debug, Clone)]
pub struct LoRefresher {
    pub host: String,
    pub port: u16,
    /// Explicit path to a Python with the `uno` module; `None` = auto-detect.
    pub python: Option<PathBuf>,
    /// Explicit path to the `soffice` binary for `ensure_listener`.
    pub soffice: Option<PathBuf>,
}

impl Default for LoRefresher {
    fn default() -> Self {
        LoRefresher {
            host: "127.0.0.1".into(),
            port: DEFAULT_UNO_PORT,
            python: None,
            soffice: None,
        }
    }
}

impl LoRefresher {
    /// Refreshes all external links in every open Writer document.
    /// Returns the number of documents refreshed.
    ///
    /// Requires a reachable UNO listener — see [`LoRefresher::ensure_listener`].
    pub fn refresh_all_links(&self) -> Result<u32, ServerError> {
        let python = self.find_python()?;

        let mut child = Command::new(&python)
            .arg("-") // script on stdin, no temp files
            .arg(&self.host)
            .arg(self.port.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        child
            .stdin
            .as_mut()
            .expect("stdin piped")
            .write_all(LO_REFRESH_PY.as_bytes())?;
        let output = child.wait_with_output()?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        match output.status.code() {
            Some(0) => stdout
                .trim()
                .parse::<u32>()
                .map_err(|_| ServerError::Refresh(format!("unexpected output: {stdout:?}"))),
            Some(2) => Err(ServerError::NoListener {
                host: self.host.clone(),
                port: self.port,
            }),
            Some(3) => Err(ServerError::PythonNotFound),
            _ => Err(ServerError::Refresh(stderr.trim().to_string())),
        }
    }

    /// Makes sure a UNO listener is reachable, spawning
    /// `soffice --accept=... --norestore` if nothing listens yet.
    ///
    /// Returns [`ListenerStatus::RunningWithoutListener`] when LibreOffice is
    /// already running without the accept flag (the spawned process just
    /// forwards to it, so the listener never comes up) — surface that to the
    /// user as "please restart LibreOffice".
    pub fn ensure_listener(&self) -> Result<ListenerStatus, ServerError> {
        if self.probe(Duration::from_millis(300)) {
            return Ok(ListenerStatus::Listening);
        }

        let soffice = self
            .soffice
            .clone()
            .or_else(find_soffice)
            .ok_or(ServerError::Refresh("soffice binary not found".into()))?;
        Command::new(soffice)
            .arg(format!(
                "--accept=socket,host={},port={};urp;",
                self.host, self.port
            ))
            .arg("--norestore")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;

        // LibreOffice startup takes a few seconds; poll for the listener.
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            if self.probe(Duration::from_millis(300)) {
                return Ok(ListenerStatus::Started);
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        Ok(ListenerStatus::RunningWithoutListener)
    }

    fn probe(&self, timeout: Duration) -> bool {
        let Ok(addrs) = std::net::ToSocketAddrs::to_socket_addrs(&(self.host.as_str(), self.port))
        else {
            return false;
        };
        addrs
            .into_iter()
            .any(|a| TcpStream::connect_timeout(&a, timeout).is_ok())
    }

    fn find_python(&self) -> Result<PathBuf, ServerError> {
        if let Some(p) = &self.python {
            return Ok(p.clone());
        }
        for candidate in lo_python_candidates() {
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
        // Fall back to a system python3 that has the uno module (common on
        // Linux via the python3-uno package).
        if let Some(p) = system_python_with_uno() {
            return Ok(p);
        }
        Err(ServerError::PythonNotFound)
    }
}

/// Known locations of LibreOffice's bundled Python per platform.
fn lo_python_candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    #[cfg(target_os = "windows")]
    {
        v.push(PathBuf::from(
            r"C:\Program Files\LibreOffice\program\python.exe",
        ));
        v.push(PathBuf::from(
            r"C:\Program Files (x86)\LibreOffice\program\python.exe",
        ));
    }
    #[cfg(target_os = "macos")]
    {
        // Both layouts have existed across LO versions.
        v.push(PathBuf::from(
            "/Applications/LibreOffice.app/Contents/Resources/python",
        ));
        v.push(PathBuf::from(
            "/Applications/LibreOffice.app/Contents/MacOS/python",
        ));
    }
    #[cfg(target_os = "linux")]
    {
        v.push(PathBuf::from("/usr/lib/libreoffice/program/python"));
        v.push(PathBuf::from("/opt/libreoffice/program/python"));
        v.push(PathBuf::from("/usr/lib64/libreoffice/program/python"));
    }
    v
}

fn system_python_with_uno() -> Option<PathBuf> {
    let ok = Command::new("python3")
        .args(["-c", "import uno"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    ok.then(|| PathBuf::from("python3"))
}

fn find_soffice() -> Option<PathBuf> {
    let candidates: &[&Path] = &[
        #[cfg(target_os = "windows")]
        Path::new(r"C:\Program Files\LibreOffice\program\soffice.exe"),
        #[cfg(target_os = "macos")]
        Path::new("/Applications/LibreOffice.app/Contents/MacOS/soffice"),
        #[cfg(target_os = "linux")]
        Path::new("/usr/bin/soffice"),
        #[cfg(target_os = "linux")]
        Path::new("/usr/bin/libreoffice"),
    ];
    candidates
        .iter()
        .find(|p| p.is_file())
        .map(|p| p.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_listener_probe_is_false() {
        // Port 1 on localhost is essentially never listening.
        let r = LoRefresher {
            port: 1,
            ..Default::default()
        };
        assert!(!r.probe(Duration::from_millis(100)));
    }

    /// Full refresh path; needs LibreOffice listening on the UNO socket:
    /// `soffice --accept="socket,host=localhost,port=2002;urp;" --norestore`
    #[test]
    #[ignore = "requires a running LibreOffice with a UNO listener"]
    fn refresh_against_live_libreoffice() {
        let n = LoRefresher::default().refresh_all_links().unwrap();
        println!("refreshed {n} documents");
    }
}
