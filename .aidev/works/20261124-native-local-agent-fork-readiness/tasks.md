# タスク · 分岐先の起動状況

- [ ] T1。観測された種類・instance・状態と時刻から、子の検知と安定、待機、実行の変更、期限を判定する。独立点検対象。
      AC: AC2, AC3
      対象: crates/server/src/runtime/ws/agent_fork
- [ ] T2。起動の実PTY送信後だけ、一組の操作・子を有界に登録する。既存の観測枠、現行run、起動資格、終了・記録の寿命を通す。独立点検対象。
      AC: AC1, AC2, AC3
      依存: T1
      対象: crates/server/src/runtime
- [ ] T3。通常管理WebSocketの状態読取りを厳密な要求と公開のゲートへ結線する。再接続、失効、別run、子なしと通常入出力を試験する。独立点検対象。
      AC: AC1, AC3
      依存: T2
      対象: crates/server/src/runtime/ws
- [ ] T4。固定配布物と実PTYで確認する。起動、観測、通常入力、負の対照、aidev smokeと全体の独立レビューを記録する。
      AC: AC1, AC2, AC3, AC4
      依存: T3
      対象: scripts、docs
