# 調査 · Linux端末の日本語IME入力

## 調査の問い

旧版とRustの確定テキストの経路、既存のFcitx5/Mozc隔離手順、実在するGTK端末での観測点を確認する。

## 判明した事実

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/tui/src/input/decode.ts` と `packages/tui/src/app/TuiApp.ts` は外側端末からのキーをTUI入力へ通す。日本語候補の生成は外側の端末・IMEが行う。
- Rustの `crates/tui/src/input.rs::Decoder` は外側PTYから来たUTF-8の分割を扱う。 `crates/tui/src/input/tests.rs::committed_text_control_keys_and_utf8_survive_split_reads` と `scripts/smoke_terminal_input.py` は、既に確定したUTF-8を実PTYへ流す。これらの試験には実IMEの変換や確定がない。
- `scripts/smoke_desktop_webview_ime.py::ime` はユーザーの設定から独立したFcitx5/Mozcと、変換後に日本語を入力する操作を持つ。 `scripts/smoke_terminal_clipboard.py::x11` は実Xvfbを隔離する。 `scripts/smoke_desktop_webview.py::physical_type` はXTestでキーを送る。
- 現行環境にはGTK 3用のGObject IntrospectionとVTE 0.76.0がある。隔離X11でVTEの `spawn_async` から実子を起動し、`child-exited` を受信した。 `Vte.Terminal::commit` は端末が送る文字列を観測できる。
- インストール済みFcitx5の `libdbusfrontend.so` に `org.fcitx.Fcitx.InputContext1` と `UpdateFormattedPreedit` がある。専用D-Busのpreedit通知と、VTEの確定、Rustの管理WSと選択した実PTYを続けて観測できる。

## 実装アンカー

- `scripts/smoke` のLinux TUIと既存IMEの起動分岐。隔離とログイン、Fcitx、実ペインの試験部品を共用する。
- `crates/tui/src/input.rs::Decoder` と `crates/tui/src/interactive.rs::Interactive` は、実験で入力境界に問題が見つかった場合の調査先。

## 設計への申し送り

VTEを試験用の端末として起動し、製品の依存とはしない。変換前の通常キー、実IMEが発行した変換候補、確定時にVTEから出る文字、通常管理WSのペインとrun、末端PTYに書かれた実バイトを順に照合する。

隔離X11のVTE試行で、Fcitx5/MozcがD-Busへ候補「日本」を出し、VTEの `commit` は確定前まで `a` の一件、Enter後に `日本` の一件を追加した。製品TUIとペインをつなぐ受入試験は後続工程で行う。
