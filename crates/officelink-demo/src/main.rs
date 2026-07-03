//! End-to-end demo of officelink.
//!
//! Run it, paste into Word / LibreOffice Writer, then press Enter here and
//! watch the document image update (add-in / UNO push, or F9 as fallback).

mod png_gen;

use std::io::BufRead;
use std::path::PathBuf;

use officelink_core::{LinkConfig, MarkupOptions, ObjectId, RegisterOptions, Workspace};
use officelink_server::{LinkServer, LoRefresher, NotifyServer};

const SCHEME: &str = "officelinkdemo";
const OBJECT_ID: &str = "demo1";

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();

    // Invoked by the OS when the user clicks officelinkdemo://edit/<id> in a
    // document — this is where a real app would open its editor.
    if let Some(url) = arg_value(&args, "--handle-url").or_else(|| {
        args.iter()
            .find(|a| a.starts_with(&format!("{SCHEME}://")))
            .cloned()
    }) {
        println!("edit request received: {url}");
        return Ok(());
    }

    if args.iter().any(|a| a == "--register-scheme") {
        let exe = std::env::current_exe()?;
        officelink_core::register_url_scheme(SCHEME, &exe, "--handle-url {url}")?;
        println!("registered {SCHEME}:// to {}", exe.display());
        return Ok(());
    }

    let root = arg_value(&args, "--root")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("officelink-demo"));

    let cfg = LinkConfig {
        scheme: Some(SCHEME.into()),
        ..Default::default()
    };
    let mut ws = Workspace::open(&root, cfg)?;

    let id = ObjectId::parse(OBJECT_ID)?;
    let mut count: u32 = 1;
    ws.register(
        &RegisterOptions {
            id: Some(id.clone()),
            label: Some("officelink demo".into()),
            dpi: Some(96),
        },
        &png_gen::render_demo(count),
    )?;

    let http = LinkServer::start(&ws, None)?;
    let notify = NotifyServer::start(None)?;
    let lo = LoRefresher::default();

    println!("workspace: {}", root.display());
    println!(
        "image URL: {} (serving on port {})",
        ws.image_url(&id),
        http.local_port()
    );
    println!("edit URL:  {}", ws.edit_url(&id).unwrap());
    println!("WebSocket: ws://127.0.0.1:{}", notify.local_port());
    println!();

    match ws.copy_to_clipboard(&id, &MarkupOptions::default()) {
        Ok(()) => println!("Link markup copied to the clipboard — paste into Word (RTF) or LibreOffice Writer (HTML)."),
        Err(e) => {
            println!("(clipboard unavailable: {e})");
            let m = ws.markup(&id, &MarkupOptions::default())?;
            println!("HTML fragment:\n{}", m.html);
        }
    }
    println!();
    println!("Press Enter to update the image (q + Enter to quit).");

    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        if line?.trim() == "q" {
            break;
        }
        count += 1;
        ws.update(&id, &png_gen::render_demo(count))?;
        print!("updated to seq {count}: ",);

        match notify.handle().notify_updated(&ws, &id) {
            Ok(n) => print!("notified {n} Word add-in client(s)"),
            Err(e) => print!("WS push failed: {e}"),
        }
        match lo.refresh_all_links() {
            Ok(n) => println!(", refreshed {n} LibreOffice document(s)"),
            Err(e) => println!(", LibreOffice refresh skipped ({e})"),
        }
        println!("(no push channel? press F9 in Word / Edit-Links-Update in LO)");
    }
    Ok(())
}

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .cloned()
}
