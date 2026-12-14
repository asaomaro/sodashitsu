# 設計書: 通知から拡張へ進む（T7.14.notification）

## 1. サーバー側拡張通知ストアと RPC（`crates/server/src/runtime/extensions/notices.rs`）
- `ExtensionNotices` を `Arc<ExtensionNotices>` として `Shared` および `ScreenPorts` に保持し、Mutex 下の有界ストア（全体最大 64 件、拡張 run ごと最大 8 件）で管理する。
- **拡張 RPC（`ScreenPorts::features` / `handle` / `stopped`）**:
  - `notice.publish`: パラメーター `{"title": String (1..=120 bytes, 制御文字禁止), "body": Option<String> (0..=512 bytes), "workspace_id": Option<UUID>, "ttl_seconds": Option<u64> (1..=3600, 既定 300)}`。
    - 呼び出し元の `RunContext` から `c.authority.key()`（`extension_key`）と `c.authority.run_id().as_str()`（`run_id`）を取得し、新規 UUID `notice_id` と `expires_at = Instant::now() + Duration::from_secs(ttl)` で登録し、`{"notice_id": "<uuid>"}` を返す。
  - `notice.revoke`: パラメーター `{"notice_id": "<uuid>"}`。
    - 同一 `extension_key`・`run_id` が所有する通知のみ削除し、`{"revoked": bool}` を返す（他拡張・別 run の通知は削除不可）。
  - `ScreenPorts::stopped(c)`: `c.authority.run_id()` に紐づく全通知を即時削除（自動失効）。
  - すべての参照・確認時に `expires_at <= Instant::now()` の期限切れ通知を自動削除。
- **サーバー HTTP API（`crates/server/src/runtime/http.rs`）**:
  - `GET /api/v1/extension-notices`（セッション認証必須、未認証 401）: 有効な通知一覧 `{"notices": [{"notice_id", "extension_key", "run_id", "title", "body", "workspace_id"}]}` を返す。
  - `POST /api/v1/extension-notices/confirm-open`（セッション認証必須、未認証 401、JSON ボディ上限 2 KiB、キー厳格検証 `notice_id`, `extension_key`, `run_id`）:
    - 該当 `(notice_id, extension_key, run_id)` が有効かつ期限内なら `{"status": "current", "extension_key": ..., "run_id": ..., "workspace_id": ...}`（HTTP 200）。
    - 不在・失効・run 不一致なら `{"status": "stale"}`（HTTP 200）。

## 2. サンプル拡張へのオプトイン通知操作追加（既存契約は完全維持）
- `crates/extension-sdk/examples/app.rs` および `packages/extension-sdk/examples/app.mjs` では、引数 `--enable-notices` が渡された場合のみ `app.register` へ `notify`（`notice.publish` を呼ぶ）と `revoke_notice`（`notice.revoke` を呼ぶ）を追加登録する。
- 引数なし（既定 `args: []`）では従来どおり `['increment', 'echo']` のみを登録するため、`scripts/smoke_app_sdk.py` や `web/tests/apps-integration.spec.ts` の厳密一致アサーションを一切壊さない。

## 3. ループバック HTTP 許可・デスクトップクライアント・通知窓 UI
- **`crates/management-client/src/loopback.rs`**:
  - `is_allowed_api_path` に `/api/v1/extension-notices` と `/api/v1/extension-notices/confirm-open` を追加し単体テストを更新。
- **`crates/desktop-assistant/src/extension_notices.rs`**（`crates/desktop-assistant/src/lib.rs` で公開、単体テスト付き）:
  - `ExtensionNotice { notice_id: Uuid, extension_key: String, run_id: String, title: String, body: String, workspace_id: Option<Uuid> }`
  - `ConfirmResult { Current, Stale }`
  - `list_notices(endpoint, session)`（`GET /api/v1/extension-notices`）
  - `confirm_open(endpoint, session, &notice)`（`POST /api/v1/extension-notices/confirm-open`）
- **`crates/desktop-assistant/src/main.rs`（`notices` 窓 `操舵室の待機通知`）**:
  - 既存の待機通知 UI の下部に拡張通知パネルを追加（AT-SPI 名: `拡張通知を更新`、`拡張通知`、`拡張へ進む`、`拡張通知結果`）。
  - `拡張通知を更新` はバックグラウンドワーカー経由で `list_notices` を呼び、`拡張通知` コンボボックスと `拡張通知結果`（`拡張通知: N 件取得` / `拡張通知はありません`）を更新する。
  - `拡張へ進む` は選択中通知に対して `confirm_open` を呼び、`Current` のときのみ同一ディレクトリーの `soda-desktop-webview --url http://<endpoint.address()>` を起動・`Child` 追跡（窓閉鎖時に回収）して `拡張専用窓を開きました` を表示。`Stale` のときは起動せず `この拡張通知は失効しました` を表示。

## 4. 実機スモーク（`scripts/smoke_desktop_extension_notification.py`）
- 隔離 `soda serve` 上で Rust 拡張（`examples/app`、`args: ["--enable-notices"]`）および Node.js JS 拡張（`app.mjs`、`args: ["--enable-notices"]`）を承認・起動し、`DISPLAY=:98 dbus-run-session` 上で以下を検証:
  1. 未認証 `GET /api/v1/extension-notices` / `POST /api/v1/extension-notices/confirm-open` → HTTP 401。
  2. 拡張の `notify` 操作（`/api/v1/plugin-operations/call`）で通知を発行 → `soda-desktop-assistant notices --url <URL> --workspace <UUID>` で `拡張通知を更新` → `拡張通知: 1 件取得` → `拡張へ進む` → `拡張専用窓を開きました`。
  3. 拡張の `revoke_notice` 操作で通知を明示失効 → 同じ通知窓のまま `拡張へ進む` → `この拡張通知は失効しました` を確認。
  4. 再度 `notify` で通知発行後、拡張を無効化（`extensions/change` disable）して自動失効させ、`GET /api/v1/extension-notices` が空かつ `confirm-open` が `stale` になることを確認。
  5. 通知窓終了（exit 0・子回収）後にサーバーと対象 PTY（同一 `run_id`）が継続していることを確認。
