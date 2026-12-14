# 設計書: Windowsの端末で通常操作と再接続を行う（T9.02.windows）

## 1. クレート設定（`crates/tui/Cargo.toml`）
- `[dependencies]` の `tokio` へ `"sync"` feature を追加（または `[target.'cfg(target_os = "windows")'.dependencies]` で有効化）し、Windows 上で `tokio::sync::mpsc` を利用可能にする。
- `[target.'cfg(target_os = "windows")'.dependencies]` に `windows-sys = { version = "=0.61.2", features = ["Win32_Foundation", "Win32_System_Console"] }` を追加（既に `Cargo.lock` にある同版を再利用、追加ダウンロードなし）。
- `crates/tui/src/lib.rs` は `#![forbid(unsafe_code)]` を維持。`screen::paint`, `screen::reconnecting`, `projection::Projection`, `connection::{Endpoint, IncomingFrame, KEEPALIVE_INTERVAL, TabScope}` を `pub`（必要に応じて `screen::reconnecting` を `pub` 化）として `src/bin/soda_tui.rs` から利用する。
- `[[bin]] name = "soda-tui" path = "src/bin/soda_tui.rs"` を追加。

## 2. Windows TUI バイナリー（`crates/tui/src/bin/soda_tui.rs`）
- **CLI 解析（OS 非依存・単体テスト対象）**:
  - `--help` / `-h` → exit `0`
  - `--url <LOOPBACK_HTTP>`・`--pane <UUID>`・任意 `--cols <N>`・`--rows <N>`（既定は実コンソール寸法、非コンソール時は `120x36`）
  - 欠落・重複・非ループバック・不正 UUID → exit `2`
  - `SODA_SESSION` 未設定または形式不正 → exit `2`
- **プレフィックス入力デコーダー `PrefixDecoder`（OS 非依存・単体テスト対象）**:
  - 通常バイトはそのまま転送。
  - `0x02`（`Ctrl+B`）を受信するとプレフィックス待ちへ遷移:
    - 次が `b'q'` / `b'Q'` → `Detach`（正常離脱 exit `0`）
    - 次が `0x02` → リテラル `[0x02]` を転送
    - それ以外 → `[0x02, b]` を転送
- **Win32 コンソール RAII ガード（`#[cfg(target_os = "windows")] mod console`）**:
  - `GetStdHandle(STD_INPUT_HANDLE)` / `GetStdHandle(STD_OUTPUT_HANDLE)` の現在モードを `GetConsoleMode` で保存し、コンソールであれば `ENABLE_VIRTUAL_TERMINAL_PROCESSING`（stdout）と `ENABLE_VIRTUAL_TERMINAL_INPUT`（stdin、行入力・エコー・シグナル処理を外す）を有効化する。パイプ／リダイレクト時（`GetConsoleMode == 0`）はノーオペレーションで安全に継続。
  - `Drop` 時に保存済みモードを `SetConsoleMode` で必ず復元し、`\x1b[?25h\x1b[0m` を出力する。
  - `console_size()` は `GetConsoleScreenBufferInfo` から `(cols, rows)` を取得し、非コンソール時は引数指定値または `(120, 36)` を返す。
- **イベントループと同一 `run_id` 自動再接続**:
  - 専用バックグラウンドスレッドで `std::io::stdin().read(&mut buf)` を読み取り、`tokio::sync::mpsc` で非同期ループへ渡す（コンソール・パイプ双方で動作）。
  - 初回接続: `endpoint.connect(pane, &session).await` → `initial_run_id = conn.target.run_id`・`tab_scope = conn.tab_scope()` を記録。
  - メインループ（`tokio::select!`）:
    - `reader.next_frame()`:
      - `Ok(IncomingFrame::Terminal(text))` を `Projection::apply` で適用し、確定フレームの `sequence` を `writer.ack(sequence).await` で応答しつつ `screen::paint` を stdout へ出力・flush する。
      - `Ok(IncomingFrame::Reply(text))` は保留中の `PendingInput::accept(&text)` で照合して入力送信完了を確定する。
      - `Err(Error::Transport)` 時は再接続へ遷移、`Error::Unauthorized` は exit `3`、`Error::PaneUnavailable` は exit `1`。
    - `input_rx.recv()`: `PrefixDecoder` を通して `Detach` ならループ終了（exit `0`）、出力バイト列があれば（初回 `ack` 完了後かつ直前の `PendingInput` 完了後に）`writer.input(&bytes).await` で送信し、返却された `PendingInput` を完了待ちキューで管理する（初回 `ack` 前や送信中に入力されたバイト列は有界バッファへ一時退避し、`ack`/返信完了後に順次送信する）。
    - `keepalive_tick`: `KEEPALIVE_INTERVAL` ごとに `writer.keepalive().await`。
  - 再接続ループ:
    - `screen::reconnecting(size, CursorMode::Terminal)` を stdout へ出力・flush。
    - 12 秒上限・有界バックオフ（300ms → 600ms → 1200ms → 2000ms）で `endpoint.connect_in_tab(pane, &session, tab_scope, Some(initial_run_id)).await` を試行。
    - 成功時は新しい `Reader` / `Writer` と新しい `Projection` で通常ループへ復帰。
    - `Error::Unauthorized` は exit `3`、`Error::PaneUnavailable` または 12 秒超過は exit `1`。

## 3. 実機検証（`scripts/smoke_windows_tui.py`）
- 隔離 `soda serve`（umask 077, `0700`, `SODA_*` 除去）＋実 bash PTY ペインの前に、Python stdlib の制御可能 TCP ループバック転送プロキシ（強制切断 `drop_all()` 付き）を配置。
- Windows 11 実機で `soda-tui.exe`（PE `MZ`・SHA-256 記録）を実行:
  1. CLI・認証境界: `--help` exit `0`、不正引数・非ループバック・不正 UUID・`SODA_SESSION` 未設定 exit `2`、無効 43 文字 `SODA_SESSION` exit `3`。
  2. 通常操作・UTF-8 日本語入力: `soda-tui.exe --url http://127.0.0.1:<proxy_port> --pane <pane_id>` を起動し、stdout に端末描画を確認後、stdin へ `export WIN_TUI_GUARD=alive_tui; printf 'WIN_TUI_日本語確認\n' > <out1>\n` を送信して実 PTY ファイル出力を検証。
  3. 強制切断＋同一 `run_id` 自動再接続: プロキシ側でアクティブ TCP ソケットを強制切断 → `soda-tui.exe` stdout に `"Reconnecting"` を観測 → 自動再接続後に stdin へ `printf 'WIN_TUI_RECONN:%s\n' "$WIN_TUI_GUARD" > <out2>\n` を送信し、`WIN_TUI_RECONN:alive_tui` が実 PTY に書かれることを確認。
  4. 正常離脱: stdin へ `b"\x02q"`（`Ctrl+B q`）を送信 → `soda-tui.exe` が exit `0` で終了し、サーバー側 PTY が同一 `run_id` のまま継続していることを確認。

## 4. ドキュメント・台帳
- `docs/windows-release.md` へ `soda-tui.exe` のビルド・利用・`Ctrl+B q` 離脱・同一 `run_id` 再接続および非対象範囲（`T9.03.windows` / `T9.04.windows`）を追記。
- `docs/migration/progress.json` の `T9.02.windows` のみを `accepted` に同期し、`docs/migration/progress.md`・親台帳を更新。
