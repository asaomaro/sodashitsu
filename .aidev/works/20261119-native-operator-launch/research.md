# 調査 — 引受済みの起動依頼を実行する

## 既存の製品の境界

- Node版 `packages/server/src/work/WorkAgentRequests.ts` は引受済みの依頼を追跡する。 `packages/server/src/work/WorkAgentLauncher.ts` は操作元のサーバーで依頼を確認し、ソケットと子プロセスを別に所有する。OSの起動とリモート担当の準備・継続を分けて観測する。
- Rust版 `crates/server/src/runtime/operator_requests/{records,tests}.rs` と隣の `operator_requests.rs` は台帳、通常ログインのWebSocketを使った引受、短命の値、作成元run・設定世代・物理PJの照合を実装している。手で報告した起動は作成元が保持する状態であり、実プロセスの起動証明は含まない。
- 同じruntimeで実際の起動を所有する処理を先に作る。別サーバーの実行を受け付けるには別の中継資格と作業先情報が要るため、通常のterminal-clientが起動依頼にアクセスできるようにする変更は今回は行わない。

## Rustの再利用先

- `crates/tasks/src/file.rs` のDirectoryと実行名の解決は、絶対PATHだけを検索し、作業ディレクトリのFDを実際の起動まで保持する。既存の `InitialLaunch` は実行ファイルとargvを保持する。今回は内容ファイルを読む部分を使わず、二つの固定のエンジン名と引数なしの起動を準備する。
- `crates/server/src/runtime/tasks/start.rs` と `runtime/panes/task_jobs.rs` は保存、起動の確定、実PTYと回収の順序を分ける。`runtime/panes/owner.rs` の `prepare_start` と `activate` は実PTY・端末描画の資源を確保し、起動成功のハンドルを返す。新しい実行でも通常のペインと同じ停止を使える。
- 既存extension taskの入口ではHub内で保存・物理照合・起動を待つ。新しい依頼では遅い物理照合とOS準備をHubの外に置き、Hubには現行の設定、予約したペインの保存と、起動済みの取り付けだけを渡す。拡張用 `SessionDocument::plan_task_pane` は既存タブに未起動シェルの分割を作る。今回は既存のタブ追加型 `Edit::AddTab` を使い、同じように未起動の通常シェルを保存する。再起動の際にエージェントを自動起動する保存項目は追加しない。
- `crates/workspace-files/src/fs.rs` の `project_instance` はLinuxの安定したファイルハンドル付きの物理識別を返す。保存元と起動先の照合では同一の識別を使用する。タブ追加と結果のIDは `crates/domain/src/operations.rs` に既存の編集単位がある。
- `crates/server/src/runtime/panes/hub.rs` がrunごとのペイン資格を与え、通常ログインを子の環境から除外する。専用のfixture PATHを使い、本デスクトップのClaude CodeやCodexは起動しない。

## 検証

台帳の状態を確認するだけの試験と、実行ファイルの実行・cwd・新ペインUUID・runを実際に確認する試験を両方行う。ログに引受値、プロセス診断、絶対パスを出さない。
