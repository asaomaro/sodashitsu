# 要件定義: 別機器の残るワークスペース・グラフ・予約・リモートデスクトップ導線（T13.03.remote-operations）

## 目的
`T13.03`（ワークスペース・エージェント操作の画面導線、会話・グラフ・利用状況・予約）の唯一残るマイルストーン `T13.03.remote-operations`（「別機器の残るワークスペース・グラフ・予約を使う」）を実 OpenSSH＋実 Chromium 採用済み Vue で実装・検証して受入し、`T13.03` を完全受入（12/12）とする。

## 対象範囲
- マイルストーン: `T13.03.remote-operations`（`docs/migration/progress.json`、重み `1/12`）
- 対象経路: 実 `soda serve` A → system OpenSSH（`/usr/bin/ssh`）→ `soda bridge` → 実 `soda serve` B（Xvfb `:98`）＋実 Chromium 採用済み Vue

## 受入基準
- [ ] AC1: 遠隔ワークスペース・タブ・ペイン作成と実 PTY 操作 — `crates/server/src/runtime/bridge/dispatch.rs` の `path_allowed` に `POST /api/v1/terminal-launch` を許可（`GET` は拒否）し、採用済み Vue で別機器 B へ切り替えた状態でワークスペース作成・実 B PTY 入出力・A ローカル状態非汚染が成立すること。
- [ ] AC2: 遠隔リモートデスクトップ表示・グラフ・予約境界 — 別機器 B へ切り替えた実 Chromium Vue で、① `ViewerTabBar` 経由の `RemoteDesktopWindow` が `/api/v1/machine-channels/{scope}/desktop/{connection}` 経由で B の実 Xvfb `:98` フレーム（`Linux / X11`, `<canvas>` 非ゼロ）を表示し B 側 `enabled: false` で切断・ヘルパー回収されること、② グラフ画面が操作元 A のローカルグラフとして機能し B 側ペイン候補（`graph-agent-v1`）を扱えること、③ 予約画面（`ScheduleView.vue`）が別機器選択時にローカル専用案内（`data-schedule-local-only`）を表示してボタンを無効化し、ローカル復帰時に通常表示へ戻ること、かつ `pageErrors == 0`・残存プロセス 0 であること。
- [ ] AC3: 台帳・回帰・独立レビュー — `T13.03.remote-operations` を `accepted` に同期して `T13.03` を `受入済`（12/12）へ更新し、`migration-progress.py --check --previous`、`aidev smoke`（17/17）、独立最終レビュー（`FINDINGS: 0`）、`aidev verify --strict` を通す。
