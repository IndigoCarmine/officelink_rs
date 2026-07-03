use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;

/// Atomically replaces the file at `dest` with `bytes`.
///
/// Writes to a temp file in the same directory, fsyncs, then renames over the
/// destination. Readers (Word, LibreOffice, the HTTP server) either see the
/// complete old file or the complete new file — never a torn write.
///
/// On Windows the rename fails with a sharing violation while another process
/// holds the destination open without `FILE_SHARE_DELETE`; Office does so only
/// momentarily during a refresh, so the rename is retried with exponential
/// backoff (8 attempts, ~2.5 s worst case) before giving up.
pub fn write_atomic(dest: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = dest.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("destination has no parent directory: {}", dest.display()),
        )
    })?;

    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(bytes)?;
    tmp.flush()?;
    tmp.as_file().sync_all()?;

    let mut delay = Duration::from_millis(20);
    let mut attempt = 0;
    loop {
        match tmp.persist(dest) {
            Ok(_) => return Ok(()),
            Err(e) => {
                attempt += 1;
                if attempt >= 8 {
                    return Err(e.error);
                }
                tmp = e.file;
                std::thread::sleep(delay);
                delay *= 2;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    #[test]
    fn replaces_existing_content() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("f.bin");
        write_atomic(&dest, b"first").unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"first");
        write_atomic(&dest, b"second-longer").unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"second-longer");
    }

    #[test]
    fn concurrent_readers_never_see_torn_writes() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("f.bin");

        // Two payloads with distinct lengths and fill bytes.
        let a = vec![0xAAu8; 64 * 1024];
        let b = vec![0xBBu8; 32 * 1024 + 7];
        write_atomic(&dest, &a).unwrap();

        let stop = Arc::new(AtomicBool::new(false));
        let reader = {
            let dest = dest.clone();
            let (a, b) = (a.clone(), b.clone());
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                let mut reads = 0u32;
                while !stop.load(Ordering::Relaxed) {
                    // The file must always exist and match one payload exactly.
                    let got = std::fs::read(&dest).expect("file must always exist");
                    assert!(got == a || got == b, "torn read of {} bytes", got.len());
                    reads += 1;
                }
                reads
            })
        };

        for i in 0..200 {
            write_atomic(&dest, if i % 2 == 0 { &b } else { &a }).unwrap();
        }
        stop.store(true, Ordering::Relaxed);
        let reads = reader.join().unwrap();
        assert!(reads > 0);
    }
}
