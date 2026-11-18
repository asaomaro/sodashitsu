# 作業計画 — コミット済みGitの差分

- [x] T1: 完全ID、入力、Gitが返す型、差分の制御と応答上限を定義する。
  対象: `crates/protocol/src/{lib,git_history,git_diff}.rs`、`crates/workspace-files/src/{lib,requests,values}.rs`。
  依存: なし
  AC: AC1, AC2, AC3, AC4
  点検: wireの完全IDと安全な相対FilePath、Git型と照会結果の対応、差分の整形。
  検証: 完全40/64桁、重複と余分な欄、パスの有無、missing/別型/幅違い、照会行と本文/JSON上限、LF/Tab/不正文字。
- [x] T2: 同じ物理Gitで型を確認し、最初・空・第一親・単一ファイルの差分を取得する。
  対象: `crates/server/src/runtime/git_history/{diff,mod,process,diff/tests}.rs`、`runtime/http/files/git.rs` の型エラー。
  依存: T1
  AC: AC1, AC2, AC3, AC4
  点検: 既存の固定env/子の制限、匿名の有限入力、同じ期限、用途を固定したコマンド、ls-treeのモードとpathspec。
  検証: 実Gitの通常コミットと最初・空・マージ、blob/tree/tag、SHA-256、相対パスと部分PJ、欠損/外部リンク/外部Git処理、Gitの内容不変。
- [x] T3: 履歴と差分を同じ専用枠と認証済み現在性に接続する。
  対象: `crates/server/src/runtime/git_history/{broker,broker/tests}.rs`。
  依存: T1、T2
  AC: AC2, AC3, AC4
  点検: 共通caller/世代、応答の採用、2枠と期限、切断/停止と実回収。
  検証: 実Git相当の子で2経路を混ぜた枠、別PTY、旧設定・取り消し・ログアウトの後に返答しないことを確認する。先行する子の残り期限でパッチ取得の子を中断する。
- [x] T4: 通常ログインと厳密なHTTPの差分を接続する。
  対象: `crates/server/src/runtime/{http/files,http/files/git,http/files/git/tests,bridge/service_tests}.rs`。
  依存: T1、T2、T3
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 16KiBとno-store、ワークスペースの実検証、Git型の定形応答、ブリッジと既存入口。
  検証: 通常Cookieと実Git、ルートと部分PJ、空と誤型、パスがディレクトリ、余分/重複欄、匿名/失効/実ブリッジ、既存ファイルと履歴。
- [x] T5: 使い方、実Gitと配布用起動、負対照と最終独立レビュー。
  対象: `docs/workspace-git.md`、`scripts/{smoke,smoke_git_history.py,smoke_machine_bridge.py}`、`.aidev/config.yml`、`runtime/git_history/diff/tests.rs`、検証記録。
  依存: T1、T2、T3、T4
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 実サーバーとGit、私用リポジトリ、既存回帰と着地の検証。
  検証: 本番用バイナリから通常の履歴とコミット差分、別PJ/第一親/単一ファイル、Git不変、停止/範囲/入力の負対照、隔離ビルド、最終独立レビュー。

- [x] T6: 記録された第一親の比較とgitlinkの全体表示を修正する。
  対象: `crates/server/src/runtime/git_history/{diff,diff/tests}.rs`、`docs/workspace-git.md`、設計と負対照の記録。
  依存: T1、T2、T3、T4、T5
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 浅いクローンとgraftsの影響、第一親の実体、欠損時の定形エラー、gitlinkの全体表示と単一対象の拒否。
  検証: 実Gitで浅いclone、grafts、ローカルignoreSubmodulesを用意し、旧実装で失敗して修正後に通ることを確認する。配布用と独立最終レビューを再実行する。
