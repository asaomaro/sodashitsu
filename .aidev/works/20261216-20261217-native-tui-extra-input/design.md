# Design: 20261216-20261217-native-tui-extra-input (`T9.02.extra-input`)

## 1. Kitty Keyboard Protocol 拡張デコード (`crates/tui/src/input/extended.rs`, `crates/tui/src/input.rs`) (AC1)
- **対象バイナリ**: Linux TUI は `target/release/soda` の `soda tui --input --url <url> --pane <pane_id>`（`sodashitsu-tui` クレートの `Decoder` / `ExtendedKey` を使用）。
- **修飾子・イベント種別の解析**:
  - Kitty プロトコルの修飾子パラメータは `1 + bitmask` で、`SHIFT(1) | ALT(2) | CONTROL(4) | SUPER(8) | HYPER(16) | META_KITTY(32) | CAPS_LOCK(64) | NUM_LOCK(128)` の最大 `256` を取り得る。
  - 修飾子フィールドが空（例: `CSI 97;;97u`）または `:` の前が空（例: `CSI 97;:3u`）の場合はデフォルト `1` とみなす。
  - ロックビット（`CAPS_LOCK(64) | NUM_LOCK(128)`）のみを除去し、`modifiers = ((raw_mod - 1) as u8) & 0x3f` として `SHIFT | ALT | CONTROL | SUPER | HYPER | META_KITTY` を保持する（`0` や `> 256` は拒否）。これにより `Hyper+q` や `Meta+q` が無修飾 `q`（ローカルバインド等）へ誤化けしない。
  - 修飾子フィールドのサブパラメータ `mod:event_type` で `event_type == 3`（release）の場合は `ExtendedKey::parse()` が `None` を返し、トークン全体を破棄する。`1`（press）・`2`（repeat）・省略時は受理し、未知の `event_type`（0 や >=4）は拒否する。
- **コードポイントとサブパラメータ (`codepoint[:shifted[:base]]`)**:
  - 第 1 フィールドを `:` で最大 3 要素に分割する（`codepoint`, optional `shifted`, optional `base`）。
  - `modifiers == SHIFT`（`SHIFT` のみ）かつ非空の `shifted` コードポイントが与えられた場合は `shifted` を文字として採用する（例: `49:33;2u` → `!`、`97:65;2u` → `A`）。`CONTROL`/`ALT` 等との併用時は `codepoint` を保持する。
  - 第 3 フィールド（associated text `;cp1:cp2...`）は存在しても各要素が妥当な 10 進数であれば許容し、`fields.next().is_some()` で誤拒否しない。
- **機能キーの `:event_type` 正規化とローカルルーティング**:
  - `input.rs` の `sequence()` において、終端が `A..=D | F | H | P..=S | ~` かつパラメータに `:` を含む場合（3 フィールドの XTerm `27;mod;code~` とは区別）を `Token::Extended` へルーティングする。
  - `ExtendedKey` は `Kind::Char { character, modifiers }` と `Kind::Functional { prefix_num: Option<u32>, modifiers: u8, final_byte: u8 }` を持つ。
    - `A..=D | F | H | P..=S` は `prefix_num == Some(1)`（例: `CSI 1;mod:event_type A`）のみ受理する。
    - `~` は `prefix_num.is_some()`（かつ `27;mod;code~` 以外の 2 フィールド `CSI num;mod:event_type ~`）のみ受理する。
  - エンコード規則（press/repeat 時。release `:3` は `parse()` が `None` を返して破棄）:
    - `modifiers == 0` かつ `P..=S`: SS3 `\x1bO<final>`（`\x1bOP`..`\x1bOS`、`\x1b[P` は DCH なので使わない）。
    - `modifiers == 0` かつ `A..=D | F | H`: `\x1b[<final>`。
    - `modifiers == 0` かつ `~`: `\x1b[<num>~`。
    - `modifiers > 0` かつ `A..=D | F | H | P..=S`: `\x1b[1;<mod><final>`（`<mod> = modifiers + 1`）。
    - `modifiers > 0` かつ `~`: `\x1b[<num>;<mod>~`。
  - `allows_local_binding()` / `allows_question_form()` / `allows_local_workspace()` / `allows_file_transfer()` は `Kind::Functional` で `true` を返し（`Token::Key` の `local = true` と同等）、すべてのオーバーレイおよび実 PTY で機能キーの press/repeat が動作し release で二重移動しないようにする。

## 2. 実 IBus/Mozc + GTK VTE 検証 (`scripts/smoke_terminal_ibus_ime.py`) (AC2)
- 既存の `scripts/smoke_terminal_japanese_ime.py`（X11 GTK VTE + Fcitx5/Mozc）を踏襲し、隔離 `Xvfb` + `dbus-run-session` + 実 `ibus-daemon` + `ibus-mozc` で GTK VTE 上に `target/release/soda`（`soda tui --input --url <url> --pane <pane>`）を起動する。
- 確認事項:
  1. `GTK_IM_MODULE=ibus` / `XMODIFIERS=@im=ibus` で VTE が IBus/Mozc へ接続されること。
  2. `soda tui` 起動前後をラッパーで包み、起動前後の `stty -g`（canonical / echo ビット）一致および終了コード 0 を確認する。
  3. 日本語入力（`nihon` → 変換中 preedit）の最中に実 PTY へ未確定バイトが送られないこと。
  4. 確定（Enter）で日本語文字列が実 PTY へ 1 回だけ届くこと。

## 3. 実 Wayland コンポジタ + 実 Wayland 端末検証 (`scripts/smoke_terminal_wayland_input.py`) (AC3)
- Ubuntu 公式パッケージからユーザ空間 `/tmp/soda-wayland-tools` へ `sway`・`foot`・`wtype`（および必要共有ライブラリ）を隔離展開する（root 不要・ホスト環境不変更）。
- `WLR_BACKENDS=headless` の実 `sway` 上で実 Wayland 端末 `foot` を起動し、内部ラッパーで `printf '\033[>3u'`（Kitty keyboard protocol: disambiguate + report event types 有効化）を送出してから `target/release/soda tui --input --url <url> --pane <pane>` を実行し、終了後に `printf '\033[<u'` と起動前後 `stty -g` 一致を検証する。
- `wtype` により実 Wayland キーイベント（通常キー、Shift+1 / Ctrl 系、矢印キー等の機能キー、`foot` が送出する実 Kitty press+release シーケンス、および日本語テキスト）を送信し、release による二重入力が起きず実 PTY へ期待どおり到達することと終了時の端末復元を確認する。

## 4. 検証・記録・統合 (AC4)
- 単体試験＋実 PTY 統合試験: `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-tui input::` および `target/release/soda` リビルド後の実 PTY 拡張キー検証。
- 実機スモーク: `scripts/smoke_terminal_ibus_ime.py`・`scripts/smoke_terminal_wayland_input.py` を実行。
- ドキュメント・台帳同期: `docs/tui.md`・`docs/migration/progress.json`（`T9.02.extra-input` → `accepted`、`note` 不変更、`progressNote` 追記）・`docs/migration/progress.md`・親 `tasks.md`。
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke` + 独立最終レビュー `FINDINGS: 0` + `./scripts/aidev verify --strict` 通過後、`main` マージ & push。
