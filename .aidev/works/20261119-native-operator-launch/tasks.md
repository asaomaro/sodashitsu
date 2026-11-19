# 作業計画 — 引き受けた起動依頼を実行する

- [x] T1: 起動操作と結果の型、固定した実行名と作業ディレクトリの準備を作る。
  対象: `crates/tasks/src/{operator,file}.rs` とそのテスト、現行serverの網羅分岐。
  依存: なし
  AC: AC1, AC2, AC4
  点検: 明示の起動と引受値、出力の状態と結果、利用者から実行名を渡せないこと、FDを保持する準備。
  検証: UUID・秘密・未知欄、二重状態、終端、固定の実行名、作業ディレクトリの変更。
- [x] T2: 台帳から一度だけ起動を受け付ける所有者を作る。
  対象: `crates/server/src/runtime/operator_requests.rs` と子モジュール、実接続と状態の試験。
  依存: T1
  AC: AC1, AC2, AC3, AC4
  点検: 引受の所有・失効、設定と物理PJ、2枠、権限の再確認、起動結果と再試行。
  検証: 競合、同じ画面と別画面、期限・切断・停止、結果の再取得、2枠と回収。
- [x] T3: Hubで新しいペインを保存・予約し、実際のRust PTYへ取り付ける。
  対象: `crates/server/src/runtime/{panes,panes/hub,panes/owner,panes/operator_jobs,http/work/operator}.rs` と実HTTP・PTY試験。
  依存: T1, T2
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 現行のRun・予約と保存・起動の確定、別ペインの処理、実子の所有・回収、不明と失敗。
  検証: 実WSの資格で固定名を起動、別プロジェクト、切断前後、失敗と子の終了、利用中の別ペイン、通常再起動。
- [x] T4: 配布用で起動を確認し、負対照・利用手順・独立最終レビューを記録する。
  対象: `scripts/{smoke,smoke_operator_launch.py}`、`.aidev/config.yml`、`docs/operator-requests.md`、検証記録。
  依存: T1, T2, T3
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 専用の実行ファイルで観測するcwd・TTY・UUID、全体のエラーと回収、実起動の再現。
  検証: 隔離配布用の通常HTTP・WS・PTY、失敗、負対照、最終独立レビューと停止。

- [x] T5: 確定後からOS起動までの物理プロジェクト差し替えを検出する。
  対象: 実子の起動経路、保持FDと現在の名前で照合する処理、実HTTP・PTYの回帰試験。
  依存: T3, T4
  AC: AC1, AC3, AC5
  点検: Hub待機とOS起動の間に同じパスが差し替わる場合、以前のプロジェクト・新プロジェクトのいずれも起動しない。
  検証: 実プロセスの直前で物理ディレクトリを差し替え、定形失敗と未起動ペインを観測する。
