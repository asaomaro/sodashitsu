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

- [x] T6: 起動用ペインの保存と、既存ペインの表示・入力・停止の待ちを分ける。
  対象: `crates/server/src/runtime/panes/` と実HTTP・WebSocket試験。
  依存: T5
  AC: AC3, AC4, AC5
  点検: 保存の単一所有、終了と有界な操作キュー。
  検証: 実際の保存がまだ止まっている間に、既存ペインで購読・入力・停止が完了する。
- [x] T7: 変更なしを確認できる保存失敗を通常APIで照会できるようにする。
  対象: `crates/server/src/runtime/storage.rs`、Hubの反映、実HTTP試験。
  依存: T6
  AC: AC3, AC4, AC5
  点検: 保存結果の効果と現在の状態ファイルの照合、停止が必要な不明状態。
  検証: 書込みの期限切れと変更なし、現在状態の再読取、APIの失敗結果と別ペイン。
- [x] T8: PTYの作成から子でのexecまでの物理PJ差し替えを検出する。
  対象: `crates/pty/src/linux`、使用する実際の起動経路、試験。
  依存: T5
  AC: AC1, AC3, AC5
  点検: fork後の処理、現在の名前と保持したFDとの一致、失敗分類と子の回収。
  検証: 親側の照合を通過しPTYを開いた後に差し替え、実行されず `project_changed` を返す負対照付き試験。

- [x] T9: プロセス観測の既存試験で新しい実行の出力を待つ。
  対象: `crates/pty/src/linux/observation/tests.rs`。
  依存: T8
  AC: AC5
  点検: 独立再レビューで実観測の準備と元のアサーションを確認する。
  検証: echoを無効にし、exec後の実プロセスからの出力を待って同一PIDの判定を行う。

- [x] T10: 平常時の共有Hub上限を維持し、起動用の保存待ちだけ別経路を使う。
  対象: `crates/server/src/runtime/panes/{mod,hub,operator_jobs}.rs`。
  依存: T6, T9
  AC: AC4, AC5
  点検: 既存の共有32枠、保存待ちの例外、終了と枠回収。
  検証: 以前の共有枠の回帰試験と、実保存中のWebSocket購読・入力・停止。

- [x] T11: 保存失敗後の回復判定で再読取中に置き換わった状態ファイルを検出する。
  対象: `crates/server/src/runtime/storage.rs` と実HTTP試験。
  依存: T7
  AC: AC3, AC4, AC5
  点検: 安定読取、状態ファイルの同一性、保持リース、失敗時の停止。
  検証: 回復用のFDを開いた後にファイルを置き換え、置き換えを保持したままサービスが停止する。
- [x] T12: 起動予約の終了境界を越える端末操作の順序を実接続で検証する。
  対象: `crates/server/src/runtime/panes/{mod,operator_jobs}.rs`、`storage.rs`の試験用ゲート、実HTTP・WebSocket試験。
  依存: T10, T11
  AC: AC4, AC5
  点検: 実WSの先行入力と実HTTPの後行入力、試験用ゲートの位置。
  検証: 実PTYが受理順に二つの入力を読み、振り分け・順序維持をそれぞれ外したときに落ちることを確認する。
