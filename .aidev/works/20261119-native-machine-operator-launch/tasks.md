# 作業計画 — 操作元の担当起動

- [x] T1: Aの承認と状態照会の入力、現在の権限に結び付ける台帳を作る。
  対象: crates/tasks/src/machine_launch.rs と machine_launch/ledger.rs、型と台帳の試験。
  依存: なし
  AC: AC1, AC3
  点検: 固定した選択、単一受付、結果の非公開、上限と有効期間。
  検証: 同一操作ID、別内容、同一B依頼の競合、別画面、未知・不明。
- [x] T2: Aの私用作業先を安全に用意し、固定CLIの初期指示を準備する。
  対象: crates/tasksのInitialLaunch、runtimeの状態領域と作業先。
  依存: なし
  AC: AC2, AC3
  点検: 所有、名前とFD、最大のUTF-8、固定したCLI、通常復元。
  検証: 置換、過大、同名ディレクトリ、実行体不在、指示をargvのデータにすること。
- [x] T3: Aの通常承認をBの引受、現在性の確認、Hubと実PTYへつなぐ。
  対象: runtime/machines、runtime/operator_requests、runtime/panes、HTTPの操作。
  依存: T1, T2
  AC: AC1, AC2, AC3, AC4
  点検: 受付と送信、B不明とAの現在性、保存の確定、プロセス所有、再送しないこと。
  検証: 実Bの既知拒否・応答喪失後の結果、実画面の終了、実PTY、通常のローカル起動。
- [ ] T4: 実OpenSSHでAの担当起動と通常の復元を確認する。
  対象: 配布用ワークフロー、実サーバーの試験、利用手順。
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC4
  点検: 全体点検と独立最終レビュー。
  検証: 実Rust/Nodeと実A/B、単一起動、同じIDの照会、停止、失効、復元。
