# OfficeLink PowerPoint アドイン

officelink アプリからの WebSocket プッシュ（`wss://localhost:17818`、フォールバックで `ws://127.0.0.1:17818`）を受け取り、alt テキストに `OFFICELINK:<id>` タグを持つ**図形の塗り**を `ShapeFill.setImage` で差し替えるタスクペインアドインです。

## Word 版との違い

PowerPoint の Office.js には Word の `insertInlinePictureFromBase64(..., replace)` に相当する画像の in-place 差し替えや `addImage` がありません。代わりに **`ShapeFill.setImage`（PowerPointApi 1.8）** で図形の塗りを画像に差し替えます。

- 対象は「**画像で塗りつぶした図形**（通常は四角形）」で、これに `OFFICELINK:<id>` の代替テキストを付けます。
- 素で貼り付けた画像（Picture）は塗りを差し替えられないため対象外です。図形を挿入してそこに画像を入れてください。
- 位置・サイズ・タグは図形側に残るのでプッシュ更新で維持されます。

## 開発セットアップ

```bash
npm install
npm run certs    # localhost 用開発証明書をインストール（初回のみ・要承認。Word 版で導入済みなら不要）
npm run serve    # ビルドして https://localhost:3001 で配信（Word 版の 3000 と併存可）
```

## サイドロード（macOS）

`manifest.xml` を
`~/Library/Containers/com.microsoft.Powerpoint/Data/Documents/wef/`
にコピーして PowerPoint を再起動 → ホーム → アドイン → 個人用アドイン（開発者向けアドイン）。

Windows は Word 版 README と同じ共有フォルダーカタログ方式です。

## 動作確認

1. officelink アプリ（例: `cargo run -p officelink-demo`）を起動（`wss://localhost:17818` で配信）
2. スライドに四角形を挿入し、代替テキストに `OFFICELINK:demo1` を設定
3. タスクペインを開き「connected」を確認
4. アプリ側で更新 → 図形の塗りが即座に差し替わる

## 既知の制限

- 本文スライドの図形のみ対象（スライドマスター/レイアウト上の図形は `presentation.slides` に含まれず対象外）。
- `ShapeFill.setImage` は PowerPointApi 1.8 が必要。古いビルドではタスクペインが「PowerPointApi 1.8 required」と表示して停止します。
- 画像は図形の塗りとして設定され、既定では図形の縦横比に合わせて配置されます（元画像の比率に合わせて図形を作ってください）。
