# タスク · 通常CLIの会話分岐

- [x] T1。CLIの対象とフラグ、認証・URLの既存入口、分岐と状態照会の厳密な要求・応答の型を用意する。独立点検対象。
      AC: AC1, AC2, AC3
      対象: crates/sodactl、crates/management-client
- [ ] T2。通常の管理WebSocketで現行対象を読み、開始を一回だけ送り、確定と結果不明、既定の待ちと `--no-wait`、出力・期限を結線する。独立点検対象。
      AC: AC1, AC2, AC3
      依存: T1
      対象: crates/sodactl
- [ ] T3。固定CLI・サーバーと実PTYで通常入口の成功・失敗・期限・旧CLIの対照を確認する。aidev smoke、説明と差分全体の独立最終レビューを行う。
      AC: AC1, AC2, AC3, AC4
      依存: T2
      対象: scripts、docs
