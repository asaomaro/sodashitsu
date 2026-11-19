# 作業計画 — Git の変更状況と未コミット差分

- [x] T1: ステージの区分、変更一覧、単一rawパス、応答の制限を定義する。
  対象: `crates/workspace-files/src/{requests,git_worktree,lib}.rs`、`crates/protocol/src/git_diff.rs` のPatch。
  依存: なし
  AC: AC1, AC2, AC3, AC4
  点検: NULとXY、現在PJのprefix、FilePath、rawの先頭、出力の限界。
  検証: 通常と競合、未追跡、不正UTF-8、重複、余分・欠けたJSON、モード、階層への展開、サイズと件数。
- [x] T2: 実Gitに物理作業ツリーを渡し、子の読取りと起動を制限する。
  対象: `crates/server/src/runtime/git_history/{mod,repository,process,process/confinement,process/confinement/child,worktree,worktree/tests}.rs`。
  依存: T1
  AC: AC1, AC2, AC3, AC4
  点検: ルートcwd、部分PJと祖先の許可、Landlockとseccomp、読み取りと実回収、固定されたGit引数。
  検証: 全体・部分、上位ignore、通常と競合、ステージと未ステージ、未作成のHEAD、単一リンクと外部filter、兄弟ファイルの読取り拒否、index・参照不変。
- [x] T3: 共通枠、認証、HTTPと定形エラーを接続する。
  対象: `crates/server/src/runtime/{git_history/broker,git_history/broker/tests,git_history/worktree,http/files,http/files/git,http/files/git/tests,bridge/service_tests}.rs`。
  依存: T1、T2
  AC: AC1, AC2, AC3, AC4
  点検: 実Caller資格、現行プロジェクト、共通2枠と絶対期限、file body上限、no-store、既存経路。
  検証: 実Cookie、未知・重複・上限、切替と終了、ブリッジ拒否、他Git操作と枠を共有、期限・切断と回収。
- [x] T4: 利用手順、負対照、配布用起動とレビューを行う。
  対象: `docs/workspace-git.md`、`scripts/{smoke,smoke_git_history.py,smoke_machine_bridge.py}`、`.aidev/config.yml`、検証記録。
  依存: T1、T2、T3
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 通常ログインで使う実バイナリ、範囲と無変更、起動停止、検証の再現性。
  検証: 隔離Gitから現在の状態とパッチを取得し、Gitの前後と終了を観測する。負対照、コミット差分・履歴、実ブリッジ、最終独立レビューとstrict検証を行う。

- [x] T5: Git子のメモリ・CPU上限と、親のgitlink差分を修正する。
  対象: `crates/server/src/runtime/git_history/{process/confinement/child,worktree,worktree/tests}.rs`、`docs/workspace-git.md`、設計と検証記録。
  依存: T1、T2、T3、T4
  AC: AC1, AC2, AC3, AC4, AC5
  点検: Linux子だけの実資源上限、gitlinkを集約する行と短いパッチ、外部のサブモジュール作業内容の不使用。
  検証: 実Gitの大きな追跡ファイルと小さい出力、実際に適用した上限の値、gitlinkの追加・更新・削除、配布バイナリと最終再レビュー。
