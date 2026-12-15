# 設計: 別機器の残るワークスペース・グラフ・予約・リモートデスクトップ導線（T13.03.remote-operations）

## AC 対応
- AC1: §1 ブリッジ許可ルートと `terminal_launch` 認可境界、§3 実 OpenSSH＋Chromium E2E 検証
- AC2: §2 予約画面の別機器境界表示、§3 実 OpenSSH＋Chromium E2E 検証
- AC3: §3 進捗台帳同期・標準スモーク・独立最終レビュー

## 1. ブリッジ許可ルートと `terminal_launch` 認可境界
- **`crates/server/src/runtime/bridge/dispatch.rs`**:
  - `path_allowed` の `Method::POST` 許可リストに `"/api/v1/terminal-launch"` を追加する。
  - 既存の非許可ルート（`/api/v1/workspace-organization`, `/api/v1/schedules`, `/api/v1/desktop-settings`, `/api/v1/machines`, `/api/v1/extensions`, `/api/v1/displays`）および `GET /api/v1/terminal-launch` は引き続き拒否する。
- **`crates/server/src/runtime/http/terminal_launch.rs`**:
  - `if shared.actor.is_some() { return failure(StatusCode::UNAUTHORIZED); }` の一律拒否を撤去する。
  - ブリッジ経由リクエストでは `bridge::dispatch::admit` が `Role::TerminalClient` と `actor.current()` を検証し、`session(&headers, &shared)` が `actor.secret()` を返し、`shared.clients.connection(&shared.auth, secret, connection)` が `soda-connection-id` を当該 actor の稼働 WS 接続へ束縛する。
  - ローカル直接 HTTP では `session(&headers, &shared)` が引き続き Cookie セッションを要求し、Bearer のみの要求（`requires_cookie_even_with_bearer`）は 401 で拒否され続ける。
- 単体試験で `POST /api/v1/terminal-launch` 許可・`GET /api/v1/terminal-launch` 拒否・既存非許可ルートの非退行および `http::terminal_launch` の Cookie 境界を検証する。

## 2. 予約画面の別機器境界表示（`web/adopted/packages/web/src/schedule/ScheduleView.vue`）
- サーバー・採用済み Vue の設計上、予約管理は操作元ローカル機器専用（`machines.selectedId === LOCAL_MACHINE_ID`）である。
- `isLocal` computed（`machines.selectedId === LOCAL_MACHINE_ID`）を追加し、非ローカル時は以下を厳格に適用する:
  - 「予約を登録」「更新」ボタンを `:disabled="!isLocal"` にし、`edit()` 冒頭でも `!isLocal.value` なら即時 return する。
  - `retire()` で `editing.value = false` と `error.value = ""` もリセットする。
  - `<p v-if="!isLocal" data-schedule-local-only role="status">予約は操作元のローカル機器でのみ管理できます。</p>` を表示し、`「予約はありません。」`・ジョブ一覧・`実行履歴` セクションは `v-else` / `v-if="isLocal"` で非表示にする（誤解を招く空一覧を出さない）。
  - ローカル機器へ戻した際は既存の `sync()` により通常の予約一覧・操作へ復帰する。

## 3. 検証方針（`scripts/smoke_web_remote_operations.py`）
- 既存の `scripts/smoke_machine_ssh.py` の実 A → system `/usr/bin/ssh` → paramiko SSH リレー → 実 `soda bridge` → 実 B トポロジを再利用し、B を `DISPLAY=:98`（`WAYLAND_DISPLAY` 未設定）で起動する。
- 実 Chromium（Playwright）で A へログインし、以下を連続検証する:
  1. サイドバーの機器切替（`MachineHeader`）で別機器 B（`online`）へ切替、B 側ワークスペース表示を確認。
  2. B 選択中に Vue から新規ワークスペースを作成し、さらにそのワークスペース内で新規タブ追加およびペイン分割を実行（いずれも `POST /api/v1/terminal-launch` が SSH 経由で B へ到達し、B の `/api/v1/state` に新規ワークスペース・タブ・ペインが追加され、A のローカル状態は不変）し、実 B PTY への入力・エコーを確認。
  3. B 側 `/api/v1/desktop-settings` を有効化し、B 選択中の Vue `ViewerTabBar`（`＋接続ビュー` → `＋ デスクトップ`）から `RemoteDesktopWindow` を開いて `/api/v1/machine-channels/{scope}/desktop/{connection}` 経由で `Linux / X11` バナーと `<canvas>`（`1280x800`）実フレーム描画を確認。B 側 `enabled: false` で切断・残存 `linux-x11-helper.py == 0` を確認。
  4. B 選択中に「グラフ」画面へ遷移し、操作元 A のグラフがエラーなく表示されること（`graphVisible === true`）を確認。
  5. B 選択中に「予約」画面へ遷移し、`[data-schedule-local-only]` 案内表示・ボタン無効化・「予約はありません。」非表示を確認。ローカル機器へ戻すと `[data-schedule-local-only]` が消えローカル予約画面へ復帰することを確認。
  6. 全手順通じて `pageErrors == 0`、終了後の残存 SSH / `soda bridge` / `linux-x11-helper.py` プロセス 0 を確認。
