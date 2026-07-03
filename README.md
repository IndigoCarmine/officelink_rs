# officelink_rs

Word / LibreOffice Writer に OLE 埋め込みに近い「アプリで編集・保存すると文書側の画像が更新される」体験を、実際の OLE を使わずクロスプラットフォーム（Windows / macOS / Linux）で提供する Rust ライブラリ群。

## 仕組み

1. ホストアプリはオブジェクトを PNG としてレンダリングし、`officelink-core` の `Workspace` に登録する。
2. ライブラリ内蔵の HTTP サーバー（`officelink-server::LinkServer`）が、環境に依存しない安定 URL `http://127.0.0.1:17817/o/<ID>.png` で PNG を配信する。文書にはこの URL へのリンク画像（Word: `INCLUDEPICTURE` フィールド / LibreOffice: リンク画像）として挿入する。URL にはユーザー名やファイルパスが含まれないため、**文書を別の PC に持ち出しても、その PC でアプリが動いていれば同じように解決される**。
3. 画像はカスタム URL スキーム（例 `labtool://edit/<ID>`）のハイパーリンクで包まれ、Ctrl+クリックでアプリを起動して編集できる。
4. アプリが保存すると PNG がアトミックに上書きされ、
   - **Word**: WebSocket（`NotifyServer`）→ Office.js アドインが該当画像を差し替え
   - **LibreOffice**: UNO ソケット経由（`LoRefresher`）でリンクを一括更新
   - **フォールバック**: Word で `F9`、LibreOffice で「編集 → リンク → 更新」

## クレート構成

| クレート | 役割 |
|---|---|
| `officelink-core` | オブジェクト登録・PNG アトミック上書き・マークアップ生成（RTF / HTML / フィールドコード）・クリップボード・URL スキーム登録 |
| `officelink-server` | HTTP 画像配信・WebSocket 更新通知・LibreOffice UNO リフレッシュ |
| `officelink-demo` | エンドツーエンドのデモアプリ |
| `addin/word` | Word 用 Office.js アドイン雛形（TypeScript） |

## クイックスタート

```rust
use officelink_core::{LinkConfig, MarkupOptions, RegisterOptions, Workspace};
use officelink_server::LinkServer;

let cfg = LinkConfig { http_port: 17817, scheme: Some("labtool".into()) };
let mut ws = Workspace::open_default(cfg)?;

// アプリが描画した PNG を登録
let id = ws.register(&RegisterOptions::default(), &png_bytes)?;

// 画像配信サーバーを起動（アプリの生存期間中は動かし続ける）
let _server = LinkServer::start(&ws, None)?;

// クリップボードへコピー → ユーザーは Word / LibreOffice に貼り付けるだけ
ws.copy_to_clipboard(&id, &MarkupOptions::default())?;

// 編集後、同じ ID で上書きすると文書側が更新可能になる
ws.update(&id, &new_png_bytes)?;
```

## ポータビリティの前提

- 文書内の URL はポート番号とオブジェクト ID だけで構成される（既定ポート: 17817）。ポートを変更すると既存文書のリンクが壊れるため、アプリ内で固定すること。
- 別 PC で「同じ挙動」になるのは、その PC にアプリ（とオブジェクトデータ）があり、同じポートで `LinkServer` が動いている場合。
- アプリが動いていない PC で文書を開いた場合は、貼り付け時に埋め込まれたプレビュー画像が表示される（更新のみ不可。壊れはしない）。

## 検証

自動テストは `cargo test --workspace`。Word / LibreOffice の実機確認手順は [docs/VERIFICATION.md](docs/VERIFICATION.md) を参照。

## License

MIT OR Apache-2.0
