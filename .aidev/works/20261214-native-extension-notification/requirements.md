# 要件定義: 通知から拡張へ進む（T7.14.notification）

## 目的
承認済み拡張が通知を発行・失効でき（拡張停止・無効化・TTL 経過時の自動失効を含む）、ネイティブデスクトップ通知窓（`soda-desktop-assistant notices`）から現在有効な拡張通知を確認・遷移確認（`confirm-open`）したうえで拡張専用窓（`soda-desktop-webview`）へ進める一連の導線を実装・検証し、`T7.14.notification` を受入する。

## 受け入れ基準（AC）
- [ ] AC1: 拡張通知の発行・失効・自動失効と HTTP API（サーバー＋単体テスト） — `crates/server/src/runtime/extensions/notices.rs` で拡張 RPC `notice.publish` / `notice.revoke` を提供し、拡張の停止・無効化（`ScreenPorts::stopped`）および TTL 期限超過時に自動失効させること。サーバー HTTP 入口として `GET /api/v1/extension-notices` と `POST /api/v1/extension-notices/confirm-open`（未認証 401、有効 `(notice_id, extension_key, run_id)` なら `status: "current"`、失効・不一致なら `status: "stale"`）を提供すること。
- [ ] AC2: 通知窓からの拡張通知確認・専用窓導線（デスクトップ＋単体テスト） — `crates/management-client/src/loopback.rs` で `/api/v1/extension-notices`・`/api/v1/extension-notices/confirm-open` を許可し、`crates/desktop-assistant/src/extension_notices.rs` および `crates/desktop-assistant/src/main.rs` の通知窓（`操舵室の待機通知`）へ AT-SPI 操作可能な拡張通知パネル（`拡張通知を更新`・`拡張通知` 選択・`拡張へ進む`・`拡張通知結果`）を追加すること。`confirm-open` が `current` の場合のみ `soda-desktop-webview` を起動・追跡（窓閉鎖時に回収）し、`stale` の場合は「この拡張通知は失効しました」を表示して起動しないこと。
- [ ] AC3: 実機 Linux X11 + GTK/AT-SPI + 専用 WebView スモーク（`scripts/smoke_desktop_extension_notification.py`） — 隔離 `soda serve` 上で Rust 拡張（`examples/app`）および Node.js JS 拡張（`app.mjs`）双方を用い、以下を実機確認すること:
  1. 未認証の `GET /api/v1/extension-notices`・`POST /api/v1/extension-notices/confirm-open` が HTTP 401 で拒否されること。
  2. 拡張が `notice.publish` で通知を発行 → 通知窓（`soda-desktop-assistant notices`）で `拡張通知を更新` → 通知が表示され `拡張へ進む` で `拡張専用窓を開きました` と表示されること（専用窓で拡張画面を確認）。
  3. 拡張が `notice.revoke` で明示失効させた後（または拡張を無効化・停止させた後）、通知窓で既に選択済みの旧通知から `拡張へ進む` を押すと `confirm-open == "stale"` により「この拡張通知は失効しました」と表示され専用窓が開かないこと。
  4. ウィンドウ終了後もサーバーと対象 PTY（同一 `run_id`）が継続していること。
- [ ] AC4: ドキュメント・進捗台帳・標準検証 — `docs/desktop-assistant.md` へ拡張通知の発行・失効・専用窓導線の仕様と非対象範囲（`T7.14.macos`）を追記し、`docs/migration/progress.json` の `T7.14.notification`（重み `1/6`）のみを `accepted` に同期し、`migration-progress.py --check --previous`・`aidev smoke`（17/17）・独立最終レビュー（`FINDINGS: 0`）・`aidev verify --strict` を通すこと。

## 非対象
- `T7.14.macos`（macOS）、旧 Node.js 互換・初回移行処理。
