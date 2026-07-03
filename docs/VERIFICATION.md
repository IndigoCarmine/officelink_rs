# 手動検証チェックリスト

CI には Word / LibreOffice が無いため、以下はリリース前に各 OS で手動確認する項目です。
`cargo run -p officelink-demo` を検証用ドライバーとして使います（`--root` で作業ディレクトリ変更可）。

## 準備

```bash
cargo run -p officelink-demo            # 画像配信 + WS 起動、クリップボードへコピー
```

LibreOffice を UNO リスナー付きで起動する場合:

```bash
soffice --accept="socket,host=localhost,port=2002;urp;" --norestore
```

## A. Word（Windows / macOS）

| # | 手順 | 期待結果 | 結果 |
|---|---|---|---|
| A1 | デモ起動後、Word に貼り付け | 画像（320×160 のバー模様）が表示される | |
| A2 | Alt+F9（フィールドコード表示） | `HYPERLINK "officelinkdemo://edit/demo1"` の中に `INCLUDEPICTURE "http://127.0.0.1:17817/o/demo1.png" \d \* MERGEFORMAT` がネストされている | |
| A3 | デモ側で Enter（更新）→ Word で Ctrl+A → F9 | 画像のバー数/色が変わる | |
| A4 | **http URL の INCLUDEPICTURE が警告なく解決されるか**（本方式の最重要項目。プロキシ設定の影響も確認） | セキュリティ警告なし・画像取得成功 | |
| A5 | Ctrl+クリックでハイパーリンク実行（事前に `officelink-demo --register-scheme`） | デモが `edit request received: officelinkdemo://edit/demo1` を出力（Word が確認ダイアログを挟むのは許容） | |
| A6 | 画像を選択 → 代替テキスト確認 | `OFFICELINK:demo1 officelink demo` が入っている（wzDescription → altText ラウンドトリップ） | |
| A7 | F9 更新後に A6 を再確認 | alt テキストが維持されている（失われる場合はアドイン運用を HTML 貼り付け起点にする） | |
| A8 | RTF と HTML が両方クリップボードにある状態での貼り付け | Word が RTF を選ぶこと（別形式が選ばれるなら `ClipboardFlavors` の既定を見直す） | |
| A9 | アプリ停止状態で文書を開く | 貼り付け時のプレビュー画像が表示され、エラーにならない | |

## B. Word アドイン（プッシュ更新）

addin/word/README.md の手順でサイドロードした上で:

| # | 手順 | 期待結果 | 結果 |
|---|---|---|---|
| B1 | タスクペインを開く | status が「connected」になる（**https ペイン → ws://127.0.0.1 が WebView2/WKWebView で通るかの確認を兼ねる**。ブロックされたら wss 対応を実装） | |
| B2 | デモ側で Enter | 文書内の画像が F9 なしで即座に差し替わる。デモ側に「notified 1 Word add-in client(s)」 | |
| B3 | 画像をリサイズしてから B2 | ユーザーが変えたサイズが維持される | |
| B4 | 表の中に画像を貼って B2 | 差し替わるか確認（`body.inlinePictures` のカバレッジ確認。ダメなら既知の制限として README に追記） | |
| B5 | デモ再起動 | タスクペインが自動再接続する | |

## C. LibreOffice Writer

| # | 手順 | 期待結果 | 結果 |
|---|---|---|---|
| C1 | HTML フレーバーを貼り付け（デモがクリップボード不可の環境では出力された HTML 断片を「形式を選択して貼り付け → HTML」） | 画像が表示され、**編集 → 外部ファイルへのリンク** に `http://127.0.0.1:17817/o/demo1.png` が載る（= リンクとして取り込まれている） | |
| C2 | RTF を貼り付け | 挙動を記録（リンクにならず埋め込みになる想定 → LO は HTML 経由が本線であることを確認） | |
| C3 | UNO リスナー付きで LO を起動し、デモ側で Enter | 「refreshed 1 LibreOffice document(s)」と出て画像が自動更新される。**確認ダイアログが出ないこと** | |
| C4 | リスナー無しで LO 起動中に C3 | `no UNO listener` エラーになる。`LoRefresher::ensure_listener()` が `RunningWithoutListener` を返す | |
| C5 | Ctrl+クリックでハイパーリンク実行 | デモが edit request を受け取る | |

## D. クロスプラットフォーム / 日本語

| # | 手順 | 期待結果 | 結果 |
|---|---|---|---|
| D1 | 日本語ユーザー名の Windows アカウントで A1–A4 | URL にパスが含まれないため影響なしを確認 | |
| D2 | 日本語ラベル（例「グラフ①🎉」）で登録して A1/A6 | RTF `\uN?` エスケープが正しく表示される | |
| D3 | PC-A で作った docx を PC-B（同アプリ稼働中）で開く | 画像が PC-B のレンダーで解決される（**ポータビリティの本丸**） | |
| D4 | クリップボード検査ツールで CF_HTML を確認（Windows） | StartHTML/EndHTML オフセットが日本語ラベル入りでも正しい | |
| D5 | macOS で RTF+HTML の両フレーバーが同時に載るか確認 | 両方取得できる | |

## E. スキーム登録

| # | 手順 | 期待結果 | 結果 |
|---|---|---|---|
| E1 | Windows: `officelink-demo --register-scheme` → ブラウザ等で `officelinkdemo://edit/x` を開く | デモが起動し edit request を出力 | |
| E2 | Linux: 同上（`xdg-open officelinkdemo://edit/x`） | 同上 | |
| E3 | macOS | `register_url_scheme` が UnsupportedPlatform を返すこと。アプリバンドルの Info.plist に `CFBundleURLTypes` を追加して同様の動作を確認 | |

## 検証結果の反映先

- A4 / B1 / C1 / C2 の結果次第で README の推奨フロー・`ClipboardFlavors` の既定値を調整する
- B4 の結果次第でアドインの探索範囲（headers/footers, tables）を拡張する
