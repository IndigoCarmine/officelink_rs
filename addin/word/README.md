# OfficeLink Word アドイン

officelink アプリからの WebSocket プッシュ（`ws://127.0.0.1:17818`）を受け取り、alt テキストに `OFFICELINK:<id>` タグを持つインライン画像を `insertInlinePictureFromBase64` で差し替えるタスクペインアドインです。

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
- タスクペイン（https）→ `ws://127.0.0.1` は WebView2 の「潜在的に信頼できるオリジン」ルールで許可される想定です。ブロックされる環境では `wss://` ＋ 開発証明書での配信に切り替えてください（要検証項目、docs/VERIFICATION.md 参照）
