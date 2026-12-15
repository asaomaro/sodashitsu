# 設計: 選択 SSH 先での TUI/CLI 残る補助・管理機能とローカル専用境界（T9.04.remote）

## AC 対応
- AC1: §1 TUI リモート優先通知修正、§2 `docs/tui.md` 文書整合
- AC2: §3 実 OpenSSH＋実 TUI＋実 `sodactl` E2E スモーク
- AC3: §3 進捗台帳同期・標準スモーク・独立最終レビュー

## 1. TUI リモート優先通知修正（`crates/tui/src/view/tab.rs`）
- `LocalAction::LocalWork(keys)`（`Ctrl+B b`、`crates/tui/src/view/tab.rs:622-626`）で `self.remote` の場合、`input.set_priority_notice(Some(Cow::Borrowed("Work binding unavailable on remote machine")))` を設定してから `return None` する（既存の `LocalInspection` / `LocalWorkspace` と同一パターン）。
- `LocalAction::Graph(keys)`（`Ctrl+B a`、`crates/tui/src/view/tab.rs:668-672`）で `self.remote` の場合、`input.set_priority_notice(Some(Cow::Borrowed("Graph unavailable on remote machine")))` を設定してから `return None` する。
- 単体試験で `self.remote == true` 下の `LocalWork(Open)`・`Graph(Open)` がそれぞれの優先通知を設定し入力を停止せず `local_work_keys` / `graph_keys` を積まないこと、および `self.remote == false` 下では優先通知を出さず入力を停止して `local_work_keys` / `graph_keys` を積む（ローカル時通常起動の非退行）ことを検証する。

## 2. `docs/tui.md` 文書整合
- `docs/tui.md` L183 の `Ctrl+B Shift+O` に関する矛盾文（「登録 SSH 先の一覧は従来どおり接続先の現在のワークスペースを対象とします。」）を実装どおりの記述へ修正する。
- SSH 接続先を選択中に TUI・`sodactl` で利用できる機能（機器切替・実 PTY 入出力・同一タブ内ペイン移動・スクロールバック＆コピー・ファイルアップロード・遠隔 Git 閲覧・`sodactl state/pane info/pane status/work handoff/preview helper --machine`）と、ローカル専用で優先通知を出して拒否される機能（予約・フォーク・過去会話再開・通知一覧・ペイン質問・グラフ・作業先紐付け・規約／スキル参照 `Ctrl+B i`・ローカルワークスペース／タブ／ペイン管理・クリップボード画像貼付）の対応を明記する。

## 3. 検証方針（`scripts/smoke_tui_remote_operations.py`）
- `scripts/smoke_machine_ssh.py` の実 A → system `/usr/bin/ssh` → paramiko SSH リレー → 実 `soda bridge` → 実 B トポロジを再利用し、B 上に実 Git リポジトリ付きワークスペース（`/bin/sh`）と、A 上に別ワークスペース（`/bin/sh`）を用意する。
- ① `sodactl`: `machine list`, `state --machine <B>`, `pane info/status <B_PANE> --machine <B>`（exit 0、B 状態と `run_id` 一致）、未知 `--machine` 拒否（非 0）、未認証（exit 3）。
- ② 実 `soda` TUI（外側 PTY、`soda --state-dir <A>`）:
  - `Ctrl+B m` で別機器 B を選択し、実 B PTY へシェルコマンドを送って B 上マーカーファイル生成を確認（A のローカル状態・マーカー非生成）。
  - 同一セッション内で `Ctrl+B [`（スクロールバック閲覧）→ `Esc` 復帰、`Ctrl+B G`（遠隔 Git 閲覧）→ `Esc` 復帰を確認。
  - リモート選択中に `Ctrl+B S`, `Ctrl+B F`, `Ctrl+B H`, `Ctrl+B a`, `Ctrl+B b`, `Ctrl+B w`, `Ctrl+B i`, `Ctrl+B O`（いずれも `unavailable on remote machine`）および `Ctrl+B N`（`Workspace management is available in local normal soda`）を順に送信し、いずれも外側 PTY 画面に期待する優先通知が出て無反応・異常終了しないこと、および直後も実 B PTY へ別マーカーを書き出せることを確認。
  - `Ctrl+B m` で `Local` へ戻し、`Ctrl+B S` でローカル予約画面が開くこと、`Esc` 復帰後にローカル A PTY へマーカーを書き出せることを確認。
  - `Ctrl+B q` で終了コード 0、B の元ペイン `run_id` 維持、残存 SSH / `soda bridge` プロセス 0 を確認。
