# 判断記録: 会話から拡張専用の操作をする（T7.14.conversation）

- **D1（`Loopback::api_request` / `api_get` / `api_post` の許可パス限定）**:
  - 理由: `crates/desktop-assistant` へ新たな HTTP クレート依存を追加せず `--locked` を維持するため、既存の `crates/management-client/src/loopback.rs` の所有型 HTTP/1 ループバック実装を共有化し、許可パスを `/api/v1/panes/<UUID>/status`・`/api/v1/extensions`・`/api/v1/plugin-operations/{list,call,operation}` に限定した。
- **D2（一覧・実行双方での `run_id` 一致検証）**:
  - 理由: 会話窓を開いた後に対象ペインが終了または別 `run_id` へ切り替わった場合でも、誤って古い会話コンテキストから拡張操作を実行しないよう、`verify_target` を一覧取得前と実行直前の双方で実行し、不一致時は即座に `TargetMismatch` で拒否する。
- **D3（専用窓 `Child` ハンドルの追跡と会話窓終了時の回収）**:
  - 理由: 会話窓から `拡張専用窓を開く` で起動した `soda-desktop-webview` 子プロセスが孤立しないよう、`Rc<RefCell<Vec<Child>>>` で追跡し、起動前に `try_wait()` で既終了分を回収、会話窓破棄時に残存子を終了・回収する。
