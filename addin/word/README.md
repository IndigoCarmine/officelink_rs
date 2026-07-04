# OfficeLink Word アドイン

officelink アプリからの WebSocket プッシュ（`wss://localhost:17818`、フォールバックで `ws://127.0.0.1:17818`）を受け取り、alt テキストに `OFFICELINK:<id>` タグを持つインライン画像を `insertInlinePictureFromBase64` で差し替えるタスクペインアドインです。

## 開発セットアップ

```bash
npm install
npm run certs    # localhost 用開発証明書をインストール（初回のみ・要承認）
npm run serve    # ビルドして https://localhost:3000 で配信
```

`SourceLocation` は HTTPS 必須のため、`office-addin-dev-certs` の証明書を使って `http-server` を `-S` 付きで起動します。

## サイドロード（開発者モード読み込み・審査不要）

- **Windows**: 共有フォルダーカタログを使う方法が簡単です。
  1. `manifest.xml` を置いたフォルダーを共有（自分だけの共有で可）
  2. Word → ファイル → オプション → セキュリティ センター → 信頼できるアドイン カタログ に共有パスを追加し「メニューに表示する」をオン
  3. Word 再起動 → 挿入 → アドイン → 個人用アドイン → 共有フォルダー
- **macOS**: `manifest.xml` を
  `~/Library/Containers/com.microsoft.Word/Data/Documents/wef/`
  にコピーして Word を再起動 → 挿入 → アドイン → 個人用アドイン。

## 動作確認

1. officelink アプリ（例: `cargo run -p officelink-demo`）を起動
2. Word に RTF マークアップを貼り付け（画像が表示される）
3. タスクペインを開き「connected」表示を確認
4. アプリ側で更新 → 文書内の画像が即座に差し替わる

## 既知の制限

- 本文中のインライン画像のみ対象（ヘッダー/フッター、浮動配置の画像は対象外）
- INCLUDEPICTURE フィールドの結果画像を差し替えるとフィールド自体は失われます（プッシュ更新は継続。F9 フォールバックはその画像では使えなくなります）
- タスクペイン（https）からの接続は **`wss://localhost` を優先**し、失敗時に `ws://127.0.0.1` へフォールバックします。**macOS の Word（WKWebView）は https ペインからの平文 `ws://` を mixed content としてブロックする**ため wss が必須で、これは実機（Word 16.110.2）で確認済みです。`officelink-demo` は `~/.office-addin-dev-certs` の証明書があれば自動で wss（`NotifyServer::start_tls`）で配信します。Windows の WebView2 はループバックを潜在的に信頼できるオリジンとして扱うため `ws://127.0.0.1` フォールバックが通ります。証明書は taskpane 配信と同じ `office-addin-dev-certs` のものを使うので、ブラウザは既に信頼しています。
