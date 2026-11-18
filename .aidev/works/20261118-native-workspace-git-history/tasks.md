# 作業計画 — Git履歴を保持して返す

- [x] T1: NUL区切りのGit出力とJSON応答の型を定義する。
  対象: `crates/protocol/src/{lib,git_history}.rs`。
  依存: なし
  AC: AC1, AC2, AC3, AC4
  点検: Git入力とは独立した応答上限、完全ID、親、件数と打切り、制御文字。
  検証: 40/64文字、異なる形式・重複・欠損欄、マージ、外部親、150/151、UTF-8と制御文字、JSONの長さ。
- [x] T2: PJと最寄り.gitのFDを確認し、実Gitを有界な子プロセスとして所有する。
  対象: `crates/persist/src/file/directory.rs`、`crates/workspace-files/src/{fs,lib}.rs`、`crates/server/{Cargo.toml,src/runtime/mod.rs,src/runtime/git_history/{repository,process,mod,tests}.rs}`。
  依存: T1
  AC: AC1, AC2, AC3, AC4
  点検: 固定cwd、最寄り.git、相対pathspec、環境の通信禁止、reapと名の再照合。
  検証: 実Gitで枝付き履歴・世代、空と通常フォルダ、部分PJ、最寄りの通常.git、リンクやworktreeメタデータ、実体差し替え、出力水位、プロセスグループと回収を観測する。起動側の環境は外部で起動するT5で検証する。
- [x] T3: 認証・現在PJと専用の実I/O所有、通常停止を結線する。
  対象: `crates/server/src/runtime/git_history/{broker,broker/tests,mod,tests}.rs`、`runtime/{mod,transport}.rs`。
  依存: T1、T2
  AC: AC2, AC3, AC4
  点検: 認証境界、現在性、有限2枠、期限と切断、shutdown。
  検証: 通常の資格、他runtime/ブリッジ、ログアウトとscope喪失、古いPJの結果破棄、期限後も実reapまでの枠と他PTYの応答を確認する。
- [x] T4: 通常ログインのHTTP入口を追加する。
  対象: `crates/server/src/runtime/http/{files,files/git,files/git/tests}.rs`、`runtime/{git_history/{mod,tests},bridge/service_tests}.rs`。
  依存: T1、T2、T3
  AC: AC1, AC2, AC3, AC4, AC5
  点検: スコープ、body上限、構造化した出力、通常資格、既存HTTPの動作。
  検証: 合成リポジトリを通常HTTPから取得、入力上限と制御文字、空・対象なし・失効、図のための親関係。実ブリッジを拒否し、他のファイル入口を回帰確認する。
- [x] T5: 利用手順と恒久起動確認を追加する。
  対象: `docs/workspace-git.md`、`scripts/{smoke,smoke_git_history.py,smoke_machine_bridge.py}`、`.aidev/config.yml`、検証記録。
  依存: T1、T2、T3、T4
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 実バイナリと本物のGit、対象外条件、独立した最終レビュー。
  検証: 変更のないworktree、作業先の変更、枝とマージ、APIの認証と再起動、負対照と外部配布ビルド、最終独立レビュー、ローカル着地。

- [x] T6: Gitの物理メタデータ境界とルートのコミット・参照表示を修正する。
  対象: `crates/server/src/runtime/git_history/{broker,broker/tests,mod,repository,process,process/confinement,tests}.rs`、`crates/persist/src/file/directory.rs`、実起動スクリプトと利用手順。
  依存: T1、T2、T3、T4、T5
  AC: AC1, AC2, AC3, AC4, AC5
  点検: 実Gitと子にのみ適用するファイルアクセス制限、共有オブジェクトの拒否、ルートと部分pathspec、Git参照の決定性。
  検証: 空コミットと枝のtip、フィルタに影響されない参照、通常の合成リポジトリ、共有オブジェクトとリンクの向こうにある実データ、孤立起動と通常停止の回収、負対照と最終再レビュー。

- [x] T7: Gitの実行時共有ライブラリを必要な通常ファイルだけに限定する。
  対象: `crates/server/src/runtime/git_history/{process,process/confinement,tests,broker}.rs`、利用手順と検証記録。
  依存: T2、T3、T6
  AC: AC2, AC3, AC4, AC5
  点検: 信頼済みシステムローダー、必要ファイルの厳密な読込み、待機と回収、最小権限。
  検証: 通常の実Git、外部データ拒否、Linuxのファイル制限の構成と応答、追加負対照、配布用起動と独立再レビュー。
