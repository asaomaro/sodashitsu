# 検証記録: 遠隔機器の完了を見返す（T8.17.remote-completion）

- 対象 HEAD（T1+T2 実装時点）: `40f784b93405b64ca8993df889deb860ca8c7028`
- 対象バイナリ:
  - `target/release/soda` SHA-256: `55b5e32fa8cf8c82dde3354faa0e866aa1ba710db43919cb90ad7b52a5a90576`

## 1. 静的検査・単体試験・ビルド（T1）
- `rustfmt --edition 2024 --check crates/server/src/runtime/panes/hub.rs crates/server/src/runtime/panes/notifications.rs crates/server/src/runtime/ws/notifications.rs` → exit 0
- `CARGO_BUILD_JOBS=2 cargo test --release --locked -p sodashitsu-server --lib notification` → exit 0
- `cd web && npx vitest run tests/native-notification-controller.test.ts tests/notifications.test.ts tests/notification-history.test.ts tests/notification-delivery.test.ts candidate/native-notification-open.test.ts` → exit 0（5 files, 31 passed; リモート `onOpened(true)` ワークスペース購読・`subscribeInbox` 非呼出・`resetForMachineSwitch` 隔離テスト含む）
- `npm --prefix web run build`（`vue-tsc --noEmit && vite build && node scripts/build-display.mjs`）→ exit 0
- `CARGO_BUILD_JOBS=2 cargo build --release --locked -p sodashitsu-server --bin soda` → exit 0

## 2. 実 OpenSSH A→B＋実 Chromium 採用版 Vue 遠隔完了 E2E スモーク（T2）
- `python3 -m py_compile scripts/smoke_remote_completion.py` → exit 0
- `env -u DISPLAY -u WAYLAND_DISPLAY timeout -k 5 180 /usr/bin/python3 scripts/smoke_remote_completion.py` → exit 0（25s）
  - 出力: `{"ok": true, "unauth_401_and_inbox_rejected": true, "remote_completed_live_current_state_subscribe": true, "confirm_open_deferred_resolved_and_stale_rejected": true, "vue_remote_completion_open_pty_and_switch_isolation": {"hasDoneText": true, "rxOk": true, "leakedToasts": 0, "pageErrors": []}, "live_retired_after_pty_input": true, "stale_channel_rejected_after_bridge_close": true}`
  - 検証内容:
    1. 未認証 WS（HTTP 401）およびブリッジ WS 上での `notification_inbox_subscribe` 拒否（`"authentication_required"`）
    2. B 上の正規 Claude `Stop` フック（UUID `prompt_id`）による完了通知が A の SSH ブリッジ経由 `notification_live_changed` / `notification_current` / `notification_state` / `notification_subscribe` へ `kind: "completed"`・`occurred_at` 付きで到達
    3. `notification_confirm_open`、`notification_update(status="deferred")`＋別ブリッジ WS への `notification_changed` 配信、`notification_update(status="resolved")`、および `resolved` 後・別 `run_id` での `confirm_open` 拒否
    4. 実 Chromium 採用版 Vue でリモート B へ切替→タブ 2 作成・閲覧中に完了 #2 を受信（`が完了しました` トースト表示）→「移動」クリックで対象リモートペインへ移動→`REMOTE_VUE_OK` 実 PTY 入力（B 側 `rx_log` 確認＋ブリッジライブ購読の `notices == []` 失効）→ローカル A へ復帰（`leakedToasts: 0`, `pageErrors: []`）
    5. SSH ブリッジ閉鎖後の旧チャネル拒否および `peer.errors == []`

## 3. 進捗台帳整合・標準スモーク（T3）
- `python3 scripts/migration-progress.py --check --previous <base-main-19179efa>` → exit 0
  - `OK: 受入重み 62.52/67 (93.3%）、完全受入 49/67 (73.1%)。行内訳: 完全 49、部分 18、未受入 0。段階: 受入済み 194/225 件（件数は参考値。重み率の分母は行数）`
- `env -u DISPLAY -u WAYLAND_DISPLAY ./scripts/aidev smoke` → exit 0（17/17 PASS, 4m41s）
