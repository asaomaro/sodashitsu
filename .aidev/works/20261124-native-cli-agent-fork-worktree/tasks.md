# タスク · 通常CLIのworktree分岐

- [x] T1。既存の管理クライアントにGit事前確認と開始、部分的結果の応答型・UUID照合を加える。独立点検対象。
      AC: AC1, AC2, AC3
      対象: crates/management-client
- [x] T2。CLIの明示フラグから通常管理で一回だけ作成し、子の状態取得、既知のパスと終了結果をつなぐ。独立点検対象。
      AC: AC1, AC2, AC3
      依存: T1
      対象: crates/sodactl
- [x] T3。固定配布の実Git・実PTYと旧CLIで正常、失効、待機、効果とパス、既存の同じ場所への分岐を観測し、利用手順と独立最終レビューを記録する。
      AC: AC1, AC2, AC3, AC4
      依存: T2
      対象: scripts、docs
