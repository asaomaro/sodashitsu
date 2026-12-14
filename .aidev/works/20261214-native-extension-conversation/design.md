# 設計書: 会話から拡張専用の操作をする（T7.14.conversation）

## 1. ループバック HTTP 補助と拡張操作クライアント
- **ループバック HTTP 補助（`crates/management-client/src/loopback.rs`）**:
  - 追加依存なし（`--locked` 維持）で既存の `Loopback` へ有界 HTTP メソッド `api_request(method, path, session, body)` を追加する。
  - 許可パスを `/api/v1/panes/<UUID>/status`・`/api/v1/extensions`・`/api/v1/plugin-operations/{list,call,operation}` のみに制限し、`Host`・`Origin`・`Cookie: soda_rust_session=<session>`・`Content-Type: application/json`（body あり時）・`Connection: close` を付与して応答ステータスと有界バイト列を返す。
- **拡張操作クライアント（`crates/desktop-assistant/src/extension_actions.rs`）**:
  - OS 非依存のクライアントロジックとパーサーを提供し、単体テスト可能とする（`crates/desktop-assistant/src/lib.rs` から `pub mod extension_actions;` を公開）。
  - **型定義**:
    - `SelectorKind`（`"pane"` / `"workspace"`）と `ExtensionOperation { extension_key, extension_id, operation, description, selector_kind, selector_id }`
    - `ActionError`: `Unauthorized`, `TargetMismatch(String)`, `InvalidParams(String)`, `Rejected(String)`, `Transport(String)`
    - `OperationOutcome { operation_id: Uuid, status: String, result_json: Option<String>, error: Option<String>, author_error: Option<String> }`（サーバーのワイヤー表現 `journal.rs:118` に合わせ `result_json` は JSON 文字列 `Option<String>`、`author_error` は `Option<String>` で保持）
  - **対象一致検証（`verify_target(endpoint, session, target)`）**:
    - `GET /api/v1/panes/{target.pane_id}/status` を認証 Cookie 付きで照会。
    - HTTP 401/403 → `ActionError::Unauthorized`。
    - `status != "running"` または `run_id != target.run_id` → `ActionError::TargetMismatch`。
  - **操作一覧取得（`list_for_target(endpoint, session, target)`）**:
    1. `verify_target` で会話対象の `run_id` 一致を検証。
    2. `GET /api/v1/extensions` の応答 `{"extensions": [{"key": ..., "id": ..., "state": "running", ...}]}` から `state == "running"` の承認済み拡張（`key`, `id`）を取得。
    3. 各拡張について `POST /api/v1/plugin-operations/list` へ `{"extension_key": key, "target": {"kind": "pane", "id": target.pane_id, "instance_id": null}}` を試行し、非 200 の場合は `kind: "workspace", id: target.workspace_id` を試行。取得できた `operations[]` を `ExtensionOperation` の一覧へまとめる。
  - **操作実行と結果待機（`invoke_for_target(endpoint, session, target, op, params_text)`）**:
    1. `params_text` を JSON として解析（空文字は `{}` 扱い、JSON オブジェクト以外は `ActionError::InvalidParams`）。
    2. 実行直前に `verify_target` を再検証（旧 `run_id` や終了済みペインに対して拡張を呼ばない）。
    3. 新規 UUID `call_id` を採番し、`POST /api/v1/plugin-operations/call` へ `{"call_id": call_id, "extension_key": op.extension_key, "target": {"kind": op.selector_kind, "id": op.selector_id, "instance_id": null}, "operation": op.operation, "params": params}` を送信（HTTP 202 / 200）。
    4. `status` が `"queued"` または `"running"` の間、有界タイムアウト（10 秒上限、100ms 間隔）で `POST /api/v1/plugin-operations/operation`（`{"operation_id": call_id}`）をポーリングし、サーバー定義の終端状態（`succeeded` / `rejected` / `uncertain`）またはタイムアウトを `OperationOutcome` で返す。

## 2. ネイティブ会話窓 UI（`crates/desktop-assistant/src/linux/conversation_window.rs`）
- `window(endpoint, session, target, updates, refresh_requests)` へ拡張操作パネルを追加（既存の会話本文・更新ボタン・状態表示は維持）。
- **ウィジェット構成と AT-SPI 名**:
  - ツールバー行: `拡張操作を更新`（`gtk::Button`）、`拡張操作`（`gtk::ComboBoxText`）、`拡張専用窓を開く`（`gtk::Button`）
  - 実行行: `拡張操作引数`（`gtk::Entry`, 初期値 `{}`）、`拡張操作を実行`（`gtk::Button`）
  - 結果行: `拡張操作結果`（`gtk::Label`, selectable, wrap）
- **非同期実行と安全なライフサイクル**:
  - `拡張操作を更新` / `拡張操作を実行` は既存の `tokio` ランタイム（専用 `mpsc` コマンドチャネル）で実行し、結果を `glib::idle_add_once` または `watch`/`mpsc` 経由で GTK メインスレッドのウィジェットへ反映する（UI スレッドをブロックしない）。
  - `拡張専用窓を開く` は同一バイナリーディレクトリーの `soda-desktop-webview` を `--url http://<endpoint.address()>`（通常操舵室 WebView、インプライベート設定継承）で非同期起動し、起動した `Child` ハンドルを `Rc<RefCell<Vec<std::process::Child>>>` で追跡（起動前に終了済み子プロセスを `try_wait()` で回収）する。起動失敗時は `拡張操作結果` へエラーを表示する。
  - 会話窓を閉じるとバックグラウンドワーカーを停止・回収するとともに、追跡中の未終了 `soda-desktop-webview` 子プロセスへ終了通知・回収を行い、exit `0` で終了する。

## 3. 実機スモーク（`scripts/smoke_desktop_extension_conversation.py`）
- 隔離 `soda serve`（umask 077, `0700`, `SODA_*` 除去）上で Rust 拡張（`examples/app`）および Node.js JS 拡張（`app.mjs`）を配置・承認し、ワークスペースのプライマリアプリとして起動する。
- Xvfb（`DISPLAY=:98` + `dbus-run-session`）上で `soda-desktop-assistant conversation --url <URL> --workspace <W> --pane <P> --run <R>` を起動し、AT-SPI で:
  1. `拡張操作を更新` → `拡張操作` に Rust 拡張 `increment` が列挙されることを確認 → `拡張操作を実行` → `拡張操作結果` に `成功` および `1` を確認。
  2. `拡張専用窓を開く`（および API / `soda-desktop-webview` 起動・終了確認）で専用窓側の拡張状態が `1` に更新されていることを確認。
  3. 誤った `run_id`（ランダム UUID）で起動した会話窓で `拡張操作を更新` → `対象不一致` が表示され、拡張カウントが `1` のまま変化しないことを確認。
  4. Node.js JS 拡張（`app.mjs`）でも同様に会話窓から `increment` を実行し、`成功` およびカウント更新を確認。
  5. 全ウィンドウ終了後にサーバーと対象 PTY（同一 `run_id`）が継続していることを確認。

## 4. ドキュメント・台帳
- `docs/desktop-assistant.md` へ会話窓からの拡張専用操作・対象一致検証・専用窓導線の仕様と非対象範囲（`T7.14.notification`, `T7.14.macos`）を追記。
- `docs/migration/progress.json` の `T7.14.conversation` のみを `accepted` に同期し、`docs/migration/progress.md`・親台帳を更新。
