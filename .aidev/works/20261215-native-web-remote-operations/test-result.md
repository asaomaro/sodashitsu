# 検証結果: 別機器の残るワークスペース・グラフ・予約・リモートデスクトップ導線（20261215-native-web-remote-operations）

## 対象
- Work: `20261215-native-web-remote-operations`
- Branch: `feature/native-web-remote-operations`
- Base `main`: `9a30ecef`
- 対象マイルストーン: `T13.03.remote-operations`（`1/12` → `T13.03` 全 12/12 完全受入）
- ビルド済みバイナリ: `target/release/soda`（SHA-256: `50bfcaae59e6624f0c85b785a8c8dd7411b5d7d13c004b100bba6d1a072285b4`）

## 1. 静的検査・単体試験・ビルド
- `rustfmt --edition 2024 --check crates/server/src/runtime/bridge/dispatch.rs crates/server/src/runtime/http/terminal_launch.rs` → exit 0
- `python3 -m py_compile scripts/smoke_web_remote_operations.py` → exit 0
- `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-server --lib bridge::dispatch` → PASS（exit 0）
- `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-server --lib http::terminal_launch` → PASS（exit 0）
- `cd web && npm run build && env -u DISPLAY -u WAYLAND_DISPLAY npx vitest run candidate/native-operations.test.ts` → 8/8 PASS（exit 0）
- `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-server --bin soda` → exit 0

## 2. 実 OpenSSH＋Xvfb＋Chromium 採用済み Vue E2E スモーク
- コマンド: `env DISPLAY=:98 timeout -k 5 180 /usr/bin/python3 scripts/smoke_web_remote_operations.py`
- 結果: exit 0
- 出力要約:
  - `remote_ws_tab_split_created: true`（`POST /api/v1/machine-channels/{scope}/api/v1/terminal-launch` 3 回連続 `201 Created` を明示アサート: ワークスペース作成・タブ追加・右へ分割。B 側 `/api/v1/state` で `+1` ワークスペース、`>= 2` タブ、`>= 3` ペイン確認）
  - `remotePtyEchoObserved: true`（Chromium から遠隔 B PTY へ入力したシェルコマンドが B 上で実実行され `remote_pty_echo.txt` へ `REMOTE_SSH_PTY_OK_99` を書き出したことを照合）
  - `local_state_unchanged: true`（A 側 `/api/v1/state` 非汚染）
  - `remoteDesktopBanner: "Linux / X11: OSの許可した通常画面を共有しています。色はフルカラー"`, `canvasDims: [1280, 800]`（SSH 経由 `/api/v1/machine-channels/{scope}/desktop/{connection}` で B の実 Xvfb `:98` フレーム描画）
  - `x11_helper_reaped: true`（B 側 `enabled: false` で残存 `linux-x11-helper.py == 0`）
  - `graphVisible: true`（JS・Python 双方で明示アサート）、`scheduleRemoteBoundaryOk: true`, `scheduleLocalRestoredOk: true`, `pageErrors: 0`

## 3. 進捗台帳整合・標準スモーク
- `git show 9a30ecef:docs/migration/progress.json > /tmp/prev-t1303.json && python3 scripts/migration-progress.py --check --previous /tmp/prev-t1303.json` → exit 0
  - `OK: 受入重み 62.32/67 (93.0%）、完全受入 49/67 (73.1%)。行内訳: 完全 49、部分 18、未受入 0。段階: 受入済み 192/225 件`
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke` → exit 0（全 17 本 PASS、所要 4m39s）
