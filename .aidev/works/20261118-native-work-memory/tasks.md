# 作業計画 — 固定先の作業メモ

- [x] T1: 入出力の型、名前・サイズ・版を定義する。
  対象: `crates/protocol/src/{lib,work_memory}.rs`。
  依存: なし
  AC: AC1, AC2, AC3, AC4
  点検: 厳密なJSON、必須欄、UUID、パスの持ち込み、文字数と予約名、出力項目と上限。
  検証: 3actionと空一覧、nullと更新版、未知・重複欄、不正な名前、256KiBの最悪エスケープ、最大200件、保存用絶対パスや会話IDが応答にないこと。
- [x] T2: 実runと固定revision、現在のPJを監督する所有者へ結ぶ。
  対象: `crates/server/src/runtime/work_binding/{mod,transaction,tests}.rs`。
  依存: T1
  AC: AC1, AC2, AC3, AC4
  点検: 既存の固定操作、実Callerとrun・報告、固定record、対象PJの両世代、メモと固定変更のwriter。
  検証: 固定済みの別workspace、未固定、旧revision、異なるペインと資格、終了と次の会話、同じPJの再確認、設定と実体の切替後の旧要求を検証する。待機と件数は実ファイル処理を接続したT3で再確認する。
- [x] T3: 私用領域、一覧と読取り、原子的な版付きの保存を実装する。
  対象: `crates/server/src/runtime/mod.rs`、`runtime/work_binding/{mod,memory,memory/directory,memory/tests,transaction,tests}.rs`、`crates/persist/src/atomic.rs::PreparedWrite`。
  依存: T1、T2
  AC: AC1, AC2, AC3, AC4
  点検: Root FD、各段の権限と名前、件数と一時領域、SHA-256、競合、確定・切断・停止の実効果。
  検証: 未作成のread/listが無変更、正常の保存と再読取、200/201件、256KiB、リンク・権限・特殊ファイル、inodeの再利用、固定切替と保存の相互排他、競合する版、別PTY、確定結果不明の再読み取りを実行する。
- [x] T4: 通常ログインのHTTPと本文の事前受付を接続する。
  対象: `crates/server/src/runtime/{mod,http,http/work,http/work/memory,http/work/memory_tests,panes/tests/agent_reports,bridge/service_tests}.rs`。
  依存: T1、T2、T3
  AC: AC1, AC2, AC3, AC4, AC5
  点検: ブリッジと認証、受信前の4枠、2MiB、型と処理、no-storeと定形エラー、従来の固定HTTP。
  検証: 実HTTPと通常Cookie、匿名と実ブリッジ、認証の取り消し、本文不正、下限と上限、遅い本文と切断、旧固定、保存の内容・版とエラー。既存の他経路を通して確認する。
- [x] T5: 用途と制限を説明し、隔離した配布用の起動確認を恒久化する。
  対象: `docs/work-memory.md`、`scripts/{smoke,smoke_pane_invocation.py,smoke_machine_bridge.py}`、`.aidev/config.yml`、検証記録。
  依存: T1、T2、T3、T4
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 配布バイナリと実I/Oの確認、外部環境・副作用、最終独立レビュー。
  検証: 実PTYで親会話を報告し、通常ログインの固定とメモを照合する。再起動、次の会話、別ペイン、ブリッジ、期限と競合の負対照を観測し、厳密に検証してからローカル着地する。

- [x] T6: 中断後に残る準備領域を分離し、再開できることを確認する。
  対象: `crates/persist/src/atomic.rs`、`runtime/work_binding/{memory,memory/directory,memory/tests}.rs`、`runtime/http/work/memory_tests.rs`、`scripts/smoke_pane_invocation.py`、`docs/{work-binding,work-memory}.md`。
  依存: T1、T2、T3、T4、T5
  AC: AC2, AC3, AC4, AC5
  点検: 同じ物理FS内の原子的確定、準備の所有と回収、残存物と名前境界、認証失効の優先。
  検証: 準備途中に同じ形の残存を作り、一覧と保存が続くことを再現する。根拠になる旧実装・負対照、正負の確定と名前上限、確定後ログアウトと再ログイン、実起動と最終再レビューを行う。
