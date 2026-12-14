# 要件定義: 会話から拡張専用の操作をする（T7.14.conversation）

## 目的
ネイティブデスクトップ会話窓（`soda-desktop-assistant conversation --url <URL> --workspace <W> --pane <P> --run <R>`）から、現在の会話対象（`workspace_id` / `pane_id` / `run_id`）に一致する承認済み拡張の専用操作（`plugin-operations`）を取得・実行し、結果の確認および拡張専用窓（`soda-desktop-webview`）への遷移と結果確認を一連の操作として行えるようにする。

## 受け入れ基準（AC）
- [ ] AC1: 会話と対象の一致検証（`extension_actions` モジュール＋単体テスト） — `crates/desktop-assistant/src/extension_actions.rs` で会話対象（`Target { workspace_id, pane_id, run_id }`）に対して `GET /api/v1/panes/{pane_id}/status` の `status == "running"` と `run_id` 一致を検証し、一覧取得（`GET /api/v1/extensions` + `POST /api/v1/plugin-operations/list`）および実行（`POST /api/v1/plugin-operations/call` + `POST /api/v1/plugin-operations/operation` 完了待ち）を行うこと。対象ペインの `run_id` 不一致・停止・未認証（401/403）・不正 JSON 引数は拡張を呼ばずに拒否すること。
- [ ] AC2: ネイティブ会話窓からの拡張操作 UI と専用窓導線 — `crates/desktop-assistant/src/linux/conversation_window.rs` の会話窓（`操舵室の会話`）に、AT-SPI で操作可能な拡張操作パネル（`拡張操作を更新`・`拡張操作` 選択・`拡張操作引数` 入力・`拡張操作を実行`・`拡張専用窓を開く`・`拡張操作結果` 表示）を実装し、会話窓を閉じた際にバックグラウンドワーカーおよび子プロセスを正常回収すること。
- [ ] AC3: 実機 Linux X11 + GTK/AT-SPI + 専用 WebView スモーク（`scripts/smoke_desktop_extension_conversation.py`） — 隔離 `soda serve` 上で承認済み Rust 拡張（`examples/app`）および Node.js JS 拡張（`app.mjs`）をワークスペースへ配置し、以下を実機確認すること:
  1. 会話窓（`soda-desktop-assistant conversation --url <URL> --workspace <W> --pane <P> --run <R>`）を起動し、AT-SPI で `拡張操作を更新` → Rust 拡張の `increment` を選択して `拡張操作を実行` → `拡張操作結果` に成功（`count: 1`）が表示されること。
  2. 続けて `拡張専用窓を開く`（または同一サーバーの `soda-desktop-webview`）で専用窓の拡張状態が `1` へ反映されていることを確認すること。
  3. 同一会話窓（または別起動）へ誤った／旧 `run_id` を指定した場合、対象不一致として拒否され拡張カウントが増えないこと（負対照／不一致拒否）。
  4. Node.js JS 拡張（`app.mjs`）でも同様に会話窓から `increment` を実行し、結果と専用窓反映を確認すること。
  5. 会話窓・専用窓終了後もサーバーと対象 PTY（同一 `run_id`）が継続していること。
- [ ] AC4: ドキュメント・進捗台帳・標準検証 — `docs/desktop-assistant.md` へ会話窓からの拡張専用操作と対象一致検証の仕様を追記し、`docs/migration/progress.json` の `T7.14.conversation`（重み `1/6`）のみを `accepted` に同期し（`T7.14.notification`・`T7.14.macos` は `remaining` 維持）、`migration-progress.py --check --previous`・`aidev smoke`（17/17）・独立最終レビュー（`FINDINGS: 0`）・`aidev verify --strict` を通すこと。

## 非対象
- `T7.14.notification`（通知から拡張へ進む、次 work で扱う）、`T7.14.macos`（macOS）、旧 Node.js 互換・初回移行処理。
