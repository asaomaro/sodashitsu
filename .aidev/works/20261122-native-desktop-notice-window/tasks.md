# タスク · Linuxデスクトップのエージェント待機

共通接続、購読の状態、画面との終了境界を個別に独立点検する。試験シナリオを横断と最終レビューで点検する。各タスクをローカルにコミットする。

- [ ] T1 · 管理WebSocketのローカル認証済みアップグレードを共有する。
      対象: `crates/management-client`、`crates/tui/src/connection.rs`
      依存: なし
      AC: AC1, AC2, AC3
      数値ループバックの厳格な解釈、認証、管理プロトコルとWebSocketの境界を共有し、既存端末の回帰を検証する。

- [ ] T2 · 現在の待機を、接続に結び付いた有界なスナップショットとして扱う。
      対象: `crates/protocol/src/notifications/live.rs`、`crates/desktop-assistant`
      依存: T1
      AC: AC1, AC2
      workspaceとwatch、上限、リビジョン、ハートビート、再接続を管理する。入力・通知の変更操作を送らず、認証エラーの再試行を止める。

- [ ] T3 · GTKウィンドウと管理接続を結線する。
      対象: `crates/desktop-assistant`、配布バイナリの利用文書
      依存: T2
      AC: AC1, AC2, AC3
      待機件数・ペイン・接続状態を表示し、閉じる操作を所有接続の取消と終了へ渡す。

- [ ] T4 · 隔離したネイティブ画面と実PTYで検証する。
      対象: `scripts/smoke` と専用の画面試験
      依存: T3
      AC: AC1, AC2, AC3
      Xvfbと実サーバで配布バイナリを起動し、AT-SPIの画面観測とサーバ側の接続確認を照合する。
