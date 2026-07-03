use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::atomic::write_atomic;
use crate::png_meta::png_size;
use crate::{Error, ObjectId};

/// Default port of the local image server. This value is baked into every
/// document link, so it must be identical on every PC that opens the
/// documents — treat it as part of your app's file-format contract.
pub const DEFAULT_HTTP_PORT: u16 = 17817;

const REGISTRY_FILE: &str = "objects.json";
const RENDERS_DIR: &str = "renders";
const REGISTRY_VERSION: u32 = 1;

/// Configuration of the URLs that get embedded into documents.
///
/// Everything here is machine-independent by design: documents carry only
/// `http://127.0.0.1:<http_port>/o/<id>.png` and `<scheme>://edit/<id>`, so
/// they keep working on any PC where the host app runs with the same config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkConfig {
    /// Port the [`LinkServer`](https://docs.rs/officelink-server) listens on.
    pub http_port: u16,
    /// Custom URL scheme of the host app (e.g. `"labtool"`), used for the
    /// edit hyperlink wrapped around inserted images. `None` disables the
    /// hyperlink.
    pub scheme: Option<String>,
}

impl Default for LinkConfig {
    fn default() -> Self {
        LinkConfig {
            http_port: DEFAULT_HTTP_PORT,
            scheme: None,
        }
    }
}

impl LinkConfig {
    fn validate(&self) -> Result<(), Error> {
        match &self.scheme {
            Some(s) => validate_scheme(s),
            None => Ok(()),
        }
    }
}

/// Validates a custom URL scheme name (`[a-z][a-z0-9+.-]*`, RFC 3986).
pub(crate) fn validate_scheme(s: &str) -> Result<(), Error> {
    let mut bytes = s.bytes();
    let head_ok = bytes.next().is_some_and(|b| b.is_ascii_lowercase());
    let tail_ok = bytes.all(|b| {
        b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'+' || b == b'-' || b == b'.'
    });
    if !head_ok || !tail_ok {
        return Err(Error::InvalidConfig(format!(
            "invalid URL scheme {s:?} (expected lowercase [a-z][a-z0-9+.-]*)"
        )));
    }
    Ok(())
}

/// Options for [`Workspace::register`].
#[derive(Debug, Clone, Default)]
pub struct RegisterOptions {
    /// Explicit id; `None` generates a fresh one. Registering an existing id
    /// upserts it (same semantics as `update` plus label/dpi change).
    pub id: Option<ObjectId>,
    /// Human-readable label, shown after the machine tag in image alt text.
    pub label: Option<String>,
    /// Render resolution used to convert pixels to point sizes in documents.
    /// Defaults to 96.
    pub dpi: Option<u32>,
}

/// Snapshot of a registered object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectInfo {
    pub id: ObjectId,
    pub label: Option<String>,
    pub width_px: u32,
    pub height_px: u32,
    pub dpi: u32,
    /// Bumped on every `update`; lets refresh channels discard stale pushes.
    pub seq: u64,
    pub updated: SystemTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredObject {
    label: Option<String>,
    width_px: u32,
    height_px: u32,
    dpi: u32,
    seq: u64,
    updated_ms: u64,
    /// Reserved for a future per-object edit URL override (phase 3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    edit_url: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct RegistryFile {
    version: u32,
    objects: BTreeMap<String, StoredObject>,
}

/// The object store: a root directory holding `renders/<id>.png` files and an
/// `objects.json` registry, plus the [`LinkConfig`] describing document URLs.
#[derive(Debug)]
pub struct Workspace {
    root: PathBuf,
    cfg: LinkConfig,
    objects: BTreeMap<String, StoredObject>,
}

impl Workspace {
    /// Opens (creating if needed) the default workspace at `~/.officelink`.
    pub fn open_default(cfg: LinkConfig) -> Result<Self, Error> {
        let home = dirs::home_dir()
            .ok_or_else(|| Error::Registry("cannot determine home directory".into()))?;
        Self::open(&home.join(".officelink"), cfg)
    }

    /// Opens (creating if needed) a workspace rooted at `root`.
    ///
    /// A corrupt `objects.json` is renamed to `objects.json.corrupt` and the
    /// registry restarts empty rather than failing the whole app.
    pub fn open(root: &Path, cfg: LinkConfig) -> Result<Self, Error> {
        cfg.validate()?;
        std::fs::create_dir_all(root.join(RENDERS_DIR))?;

        let reg_path = root.join(REGISTRY_FILE);
        let objects = match std::fs::read(&reg_path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
            Err(e) => return Err(e.into()),
            Ok(bytes) => match serde_json::from_slice::<RegistryFile>(&bytes) {
                Ok(reg) if reg.version == REGISTRY_VERSION => reg.objects,
                Ok(reg) => {
                    return Err(Error::Registry(format!(
                        "unsupported registry version {} (expected {REGISTRY_VERSION})",
                        reg.version
                    )))
                }
                Err(_) => {
                    let _ = std::fs::rename(&reg_path, root.join("objects.json.corrupt"));
                    BTreeMap::new()
                }
            },
        };

        Ok(Workspace {
            root: root.to_path_buf(),
            cfg,
            objects,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config(&self) -> &LinkConfig {
        &self.cfg
    }

    /// Directory the HTTP server serves images from.
    pub fn renders_dir(&self) -> PathBuf {
        self.root.join(RENDERS_DIR)
    }

    /// On-disk path of an object's PNG render.
    pub fn render_path(&self, id: &ObjectId) -> PathBuf {
        self.renders_dir().join(format!("{id}.png"))
    }

    /// Machine-independent image URL embedded into documents.
    pub fn image_url(&self, id: &ObjectId) -> String {
        format!("http://127.0.0.1:{}/o/{id}.png", self.cfg.http_port)
    }

    /// Edit hyperlink (`<scheme>://edit/<id>`) if a scheme is configured.
    pub fn edit_url(&self, id: &ObjectId) -> Option<String> {
        self.cfg.scheme.as_ref().map(|s| format!("{s}://edit/{id}"))
    }

    /// Registers an object and writes its PNG render atomically.
    ///
    /// `png` must be a complete PNG byte stream (dimensions are read from its
    /// IHDR chunk). Registering an id that already exists upserts it.
    pub fn register(&mut self, opts: &RegisterOptions, png: &[u8]) -> Result<ObjectId, Error> {
        let size = png_size(png)?;
        let id = opts.id.clone().unwrap_or_else(ObjectId::new);

        write_atomic(&self.render_path(&id), png)?;

        let prev_seq = self.objects.get(id.as_str()).map_or(0, |o| o.seq);
        self.objects.insert(
            id.as_str().to_string(),
            StoredObject {
                label: opts.label.clone(),
                width_px: size.width,
                height_px: size.height,
                dpi: opts.dpi.unwrap_or(96),
                seq: prev_seq + 1,
                updated_ms: now_ms(),
                edit_url: None,
            },
        );
        self.save()?;
        Ok(id)
    }

    /// Overwrites an object's PNG atomically at the SAME path and bumps its
    /// sequence number. Documents keep pointing at the same URL.
    pub fn update(&mut self, id: &ObjectId, png: &[u8]) -> Result<(), Error> {
        let size = png_size(png)?;
        if !self.objects.contains_key(id.as_str()) {
            return Err(Error::NotFound(id.to_string()));
        }
        write_atomic(&self.render_path(id), png)?;
        let obj = self.objects.get_mut(id.as_str()).expect("checked above");
        obj.width_px = size.width;
        obj.height_px = size.height;
        obj.seq += 1;
        obj.updated_ms = now_ms();
        self.save()
    }

    /// Removes an object and its render file.
    pub fn remove(&mut self, id: &ObjectId) -> Result<(), Error> {
        if self.objects.remove(id.as_str()).is_none() {
            return Err(Error::NotFound(id.to_string()));
        }
        match std::fs::remove_file(self.render_path(id)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        self.save()
    }

    pub fn info(&self, id: &ObjectId) -> Option<ObjectInfo> {
        self.objects
            .get(id.as_str())
            .map(|o| to_info(id.clone(), o))
    }

    pub fn list(&self) -> Vec<ObjectInfo> {
        self.objects
            .iter()
            .map(|(id, o)| to_info(ObjectId::parse(id).expect("registry keys are valid ids"), o))
            .collect()
    }

    /// Generates all markup flavors (RTF / HTML / raw field code) for an
    /// object. Pure string work apart from reading the PNG for the RTF
    /// preview when `opts.embed_preview` is on.
    pub fn markup(
        &self,
        id: &ObjectId,
        opts: &crate::MarkupOptions,
    ) -> Result<crate::LinkMarkup, Error> {
        let info = self
            .info(id)
            .ok_or_else(|| Error::NotFound(id.to_string()))?;
        let png = if opts.embed_preview {
            std::fs::read(self.render_path(id))?
        } else {
            Vec::new()
        };
        let image_url = self.image_url(id);
        let edit_url = self.edit_url(id);
        Ok(crate::markup::build(
            &crate::markup::MarkupInput {
                id,
                label: info.label.as_deref(),
                image_url: &image_url,
                edit_url: edit_url.as_deref(),
                width_px: info.width_px,
                height_px: info.height_px,
                dpi: info.dpi,
                png: &png,
            },
            opts,
        ))
    }

    /// Generates markup and places it on the OS clipboard (RTF and/or HTML
    /// per `opts.flavors`); the user then just pastes into Word/LibreOffice.
    #[cfg(feature = "clipboard")]
    pub fn copy_to_clipboard(
        &self,
        id: &ObjectId,
        opts: &crate::MarkupOptions,
    ) -> Result<(), Error> {
        let markup = self.markup(id, opts)?;
        crate::clipboard::copy(&markup, opts.flavors)
    }

    fn save(&self) -> Result<(), Error> {
        let reg = RegistryFile {
            version: REGISTRY_VERSION,
            objects: self.objects.clone(),
        };
        let json = serde_json::to_vec_pretty(&reg)
            .map_err(|e| Error::Registry(format!("serialize registry: {e}")))?;
        write_atomic(&self.root.join(REGISTRY_FILE), &json)?;
        Ok(())
    }
}

fn to_info(id: ObjectId, o: &StoredObject) -> ObjectInfo {
    ObjectInfo {
        id,
        label: o.label.clone(),
        width_px: o.width_px,
        height_px: o.height_px,
        dpi: o.dpi,
        seq: o.seq,
        updated: UNIX_EPOCH + Duration::from_millis(o.updated_ms),
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::png_meta::test_png;

    fn ws(dir: &Path) -> Workspace {
        Workspace::open(
            dir,
            LinkConfig {
                http_port: 17817,
                scheme: Some("labtool".into()),
            },
        )
        .unwrap()
    }

    #[test]
    fn register_update_remove_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = ws(dir.path());

        let id = w
            .register(
                &RegisterOptions {
                    label: Some("グラフ1".into()),
                    ..Default::default()
                },
                &test_png(640, 480),
            )
            .unwrap();

        let info = w.info(&id).unwrap();
        assert_eq!((info.width_px, info.height_px), (640, 480));
        assert_eq!(info.dpi, 96);
        assert_eq!(info.seq, 1);
        assert_eq!(info.label.as_deref(), Some("グラフ1"));
        assert!(w.render_path(&id).is_file());

        w.update(&id, &test_png(800, 600)).unwrap();
        let info = w.info(&id).unwrap();
        assert_eq!((info.width_px, info.height_px), (800, 600));
        assert_eq!(info.seq, 2);

        w.remove(&id).unwrap();
        assert!(w.info(&id).is_none());
        assert!(!w.render_path(&id).exists());
        assert!(matches!(
            w.update(&id, &test_png(1, 1)),
            Err(Error::NotFound(_))
        ));
    }

    #[test]
    fn registry_persists_across_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let id = {
            let mut w = ws(dir.path());
            w.register(&RegisterOptions::default(), &test_png(10, 20))
                .unwrap()
        };
        let w = ws(dir.path());
        let info = w.info(&id).unwrap();
        assert_eq!((info.width_px, info.height_px), (10, 20));
        assert_eq!(w.list().len(), 1);
    }

    #[test]
    fn urls_are_machine_independent() {
        let dir = tempfile::tempdir().unwrap();
        let w = ws(dir.path());
        let id = ObjectId::parse("abc123").unwrap();
        assert_eq!(w.image_url(&id), "http://127.0.0.1:17817/o/abc123.png");
        assert_eq!(w.edit_url(&id).unwrap(), "labtool://edit/abc123");

        let no_scheme = Workspace::open(&dir.path().join("x"), LinkConfig::default()).unwrap();
        assert_eq!(no_scheme.edit_url(&id), None);
    }

    #[test]
    fn corrupt_registry_is_quarantined_not_fatal() {
        let dir = tempfile::tempdir().unwrap();
        {
            let mut w = ws(dir.path());
            w.register(&RegisterOptions::default(), &test_png(1, 1))
                .unwrap();
        }
        std::fs::write(dir.path().join("objects.json"), b"{ definitely not json").unwrap();
        let w = ws(dir.path());
        assert!(w.list().is_empty());
        assert!(dir.path().join("objects.json.corrupt").is_file());
    }

    #[test]
    fn register_with_existing_id_upserts() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = ws(dir.path());
        let id = ObjectId::parse("fixed").unwrap();
        let opts = RegisterOptions {
            id: Some(id.clone()),
            ..Default::default()
        };
        w.register(&opts, &test_png(1, 1)).unwrap();
        w.register(&opts, &test_png(2, 2)).unwrap();
        let info = w.info(&id).unwrap();
        assert_eq!((info.width_px, info.height_px), (2, 2));
        assert_eq!(info.seq, 2);
        assert_eq!(w.list().len(), 1);
    }

    #[test]
    fn rejects_invalid_scheme() {
        let dir = tempfile::tempdir().unwrap();
        for bad in ["Lab", "1ab", "a b", "スキーム", ""] {
            let cfg = LinkConfig {
                http_port: 1,
                scheme: Some(bad.into()),
            };
            assert!(
                Workspace::open(dir.path(), cfg).is_err(),
                "{bad:?} should be rejected"
            );
        }
    }

    #[test]
    fn rejects_non_png_payload() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = ws(dir.path());
        assert!(matches!(
            w.register(&RegisterOptions::default(), b"JFIF..."),
            Err(Error::NotPng)
        ));
    }
}
