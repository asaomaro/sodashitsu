# 要件定義: WindowsのCLI・TUIで対応する管理操作を使う（T9.04.windows）

## 目的
Windows 11（`x86_64-pc-windows-msvc`）上のネイティブ `sodactl.exe` と `soda-tui.exe` を用い、対応するサーバー管理操作（一覧・ワークスペース／グループ整理・ペイン状態・拡張／マシン／エージェント／グラフ照会）、終了・セッション失効、および権限分離（未認証・不正入力・非ループバック拒否）を実機で検証して `T9.04.windows` を受入する。

## 受け入れ基準（AC）
- [ ] AC1: 権限分離・入力境界 — Windows 11 実機で `sodactl.exe`（PE `MZ`・SHA-256 記録）を実行し、未設定・不正引数・非ループバック HTTP が exit `2`、無効 43 文字 `SODA_SESSION` が対象管理コマンド群（`state`, `workspace list`, `workspace organize list`, `workspace organize group-create`, `ext list`, `machine list`, `agent list`, `agent integrations --json`, `graph show --json`）すべてで exit `3`（空 stdout・1 行 JSON stderr）になること。
- [ ] AC2: 管理操作の実行と TUI 連携 — 認証済み `SODA_SESSION` を用いて Windows 11 上の `sodactl.exe` から以下を実行し、すべて exit `0`・1 行 JSON で成功すること:
  - 8 種の管理照会（`state`, `workspace list`, `workspace organize list`, `ext list`, `machine list`, `agent list`, `agent integrations --json`, `graph show --json`）
  - ワークスペース作成（`workspace create`）、および `graph show --json` と `GET /api/v1/panes/<pane_id>/status` によるペイン／`run_id` 状態照会
  - 日本語 UTF-8 ラベルでのワークスペース整理（`workspace organize group-create` → `group-rename` → `set-membership` → `collapse-group` → `expand-group` → `list` 検証 → `group-delete --confirm`）
  - 作成したペインへ Windows 11 上の `soda-tui.exe` で接続し、端末描画確認後に `Ctrl+B q` で正常離脱（exit `0`）し、`graph show --json` および `/api/v1/panes/<pane_id>/status` で同一 `run_id` の継続を確認すること。
- [ ] AC3: 終了とセッション失効 — `sodactl.exe logout` が exit `0` で成功した後、同一 `SODA_SESSION` による `session` および管理コマンド群（`workspace list`, `ext list`, `machine list`）がすべて exit `3` で拒否されること。
- [ ] AC4: ドキュメント・台帳・標準検証 — `docs/windows-release.md` へ Windows CLI・TUI 管理操作の提供範囲と非対象範囲（`T9.03.windows`, `T9.04.macos`, `work mcp` 等）を明記し、`docs/migration/progress.json` の `T9.04.windows`（重み `1/12`）のみを `accepted` に同期し、`migration-progress.py --check --previous`・`aidev smoke`（17/17）・独立最終レビュー（`FINDINGS: 0`）・`aidev verify --strict` を通すこと。

## 非対象
- `T9.03.windows`（Windows 端末版のメディア・質問・通知）、`T9.04.macos`（macOS）、Linux 専用 `sodactl work mcp`、および旧 Node.js 互換・初回移行処理。
