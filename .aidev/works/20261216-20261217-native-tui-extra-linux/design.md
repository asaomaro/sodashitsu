# Design: 20261216-20261217-native-tui-extra-linux (`T9.03.extra-linux`)

## 1. OS クリップボード書き込みヘルパー (`crates/tui/src/clipboard.rs`, `crates/tui/src/view/tab.rs`) (AC1)
- **定数**: `MAX_TEXT_BYTES: usize = 64 * 1024`（`docs/tui.md:73` のコピー上限 64 KiB と一致）、`WRITE_TIME: Duration = Duration::from_secs(2)`。
- **コマンド構築 (`Source::write_command(self) -> Command`)**:
  - `Source::X11`: `tool("xclip", &["DISPLAY", "XAUTHORITY", "HOME", "PATH"])` に `["-selection", "clipboard", "-in"]`。
  - `Source::Wayland`: `wayland_tool("wl-copy")` に `["--type", "text/plain;charset=utf-8"]`。
- **`pub async fn write_text(text: &str) -> bool`**:
  - `text.is_empty() || text.len() > MAX_TEXT_BYTES` は即 `false`。
  - `local_source(None, |key| env::var_os(key))` が `None`（SSH セッション中、またはローカル X11/Wayland 不在）なら即 `false`。
  - `command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true)` で起動（`xclip` / `wl-copy` のバックグラウンドフォークが stdout/stderr FD を継承して親をハングさせないよう `Stdio::null()` を必須とする）。
  - 2 秒デッドライン内で `stdin.write_all(text.as_bytes())` → `stdin.shutdown()` → `drop(stdin)` → `child.wait()` を実行し、終了コード `0` のみ `true` を返す。タイムアウトまたはエラー時は `child.start_kill()` + `child.wait()` で確実に回収し `false` を返す。
- **`crates/tui/src/view/tab.rs` 統合**:
  - `Osc52Outcome::Sent` 分岐で `let os_copied = crate::clipboard::write_text(&candidate.text).await;` を実行し、`true` なら `"copy sent to terminal and OS clipboard"`、`false` なら既存の `"copy sent to terminal; clipboard storage unconfirmed"` を `self.leave_browse(Some(...))` へ渡す。
  - 注意: 既存 `send_osc52` の送信完了後（`Osc52Outcome::Sent` 時のみ）に実行するため、送信失敗・部分送信・取消・境界違反で OS クリップボードへ誤書込みしない。

## 2. 実環境スモーク (`scripts/smoke_terminal_extra_linux.py`) (AC2, AC3)
- **Part A: 実 GTK VTE + X11 `xclip` スクロールバックコピー (AC2)**:
  - 隔離 `unshare` + `Xvfb` 上で実 GTK VTE 内に `target/release/soda`（`soda --state-dir <tmp>` 通常起動）を起動し、ペインへ一意なマーカー行 `SODA_VTE_COPY_TOKEN_903` を出力させる。
  - VTE へ `Ctrl+B [` を送ってスクロールバック閲覧を開き、`/` で `SODA_VTE_COPY_TOKEN_903` を検索→Enter→`y` でコピーする。
  - `xclip -selection clipboard -out` で実 X11 クリップボードを読み取り、`SODA_VTE_COPY_TOKEN_903` が保存されたことを検証する。
  - 続けて通常キーを送信して実 PTY へ届くこと、`Ctrl+B q` で終了し `stty -g` が復元されることを確認する。
- **Part B: 実 Wayland Sway headless + `foot` + `wl-copy`/`wl-paste` + テキストフォールバック (AC3)**:
  - 隔離 `/tmp/soda-wayland-tools`（`sway 1.9`, `foot 1.16.2`, `wtype 0.4`, `wl-copy`, `wl-paste`, `wayland-info`）上で、`foot.ini` に `osc52=disabled` を明示設定して `foot` 内の `target/release/soda --state-dir <tmp>` を起動する（`WSL_INTEROP`/`WSL_DISTRO_NAME` は隔離 Wayland テスト環境のためアンセット）。
  - 1. **Wayland `wl-copy` スクロールバックコピー**: ペインへ `SODA_FOOT_WL_COPY_903` を出力させ、`wtype` で `Ctrl+B [` → `/` → `SODA_FOOT_WL_COPY_903` → Enter → `y` を実行し、`osc52=disabled` 下でも `wl-paste` で実 Wayland クリップボードに一致文字列が保存されたこと（= `wl-copy` ヘルパー経由の保存）を確認する。
  - 2. **Wayland PNG 画像貼り付け**: 有効 PNG を `wl-copy --type image/png` へ格納し、`wtype -M ctrl -k v -m ctrl` で `foot` 内の `soda` へ送信し、実 PTY へ引用済み PNG パスが届き保存ファイルが一致することを確認する。
  - 3. **非対象端末での Sixel テキストフォールバック + 通常 PTY 継続**: `foot 1.16.2`（`TERM=foot`、実プローブで `\x1b[?62;4;22c\x1b[6;17;8t` のみ返し XTerm DECRQM 1070/80/8452 を返さないことを確認済み）上で `SODA_TUI_IMAGES=sixel` 付きのままペインが Sixel シーケンスを出力しても、`docs/tui.md` の契約どおりテキストフォールバックして画面・通常 PTY 入力 `OK` が継続し、`Ctrl+B q` 終了時に `stty -g` が復元されることを確認する。

## 3. 記録・台帳同期・統合 (AC4)
- 単体試験: `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-tui clipboard::` および `target/release/soda` リビルド。
- 実環境スモーク: `scripts/smoke_terminal_extra_linux.py target/release/soda` 実行。
- `docs/tui.md`（73 行目の VTE/OS ヘルパー記述更新）・`docs/migration/progress.json`/`progress.md`・親 `tasks.md` 更新。
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke` + 独立最終レビュー `FINDINGS: 0` + `./scripts/aidev verify --strict` 通過後、`main` マージ & push。
