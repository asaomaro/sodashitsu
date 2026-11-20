# 調査 — 固定プロジェクトのGitをMCPへ公開

- 接続先Bの固定Git操作 status/history/diff/show は、現行CLIがすでに Aペイン→system OpenSSH→B の一件で処理する。クライアントは crates/sodactl/src/project_read.rs の Query::{GitHistory,GitStatus,GitCommitDiff,GitWorktreeDiff} で要求エンコード、応答限度、応答相関、型をまとめている。stdio側は同じ query を渡せばCLIと一致する。引数は API/CLI の型を使い、Git名/完全commit IDを独自に緩めない。
- 伝送後の公開は crates/server/src/runtime/pane_invocation/project_read.rs の ProjectQuery で振り分ける。Observe と Exec は各書き込みが Access::publish_project の元ログイン・物理回線・run の保持条件に同期する。Git 4種もこの読み取り公開に含めたい。最初のバイトがまだなら失効だけを返し、部分だけ書いた場合は追加フレームなく閉じる。編集の保存と結果不明の規則は別作業にする。
- Git diff/show のペイン応答上限は crates/protocol/src/git_history.rs の REPLY_BYTES=3 MiB、実Gitデータ上限は1 MiB。MCPは一つの text JSON に既存JSONを入れるのでエスケープによる増分を予算へ反映する。単一フレームの最大上限を明記し、事前に巨大バッファを確保しない。3 MiB付近の実在する型の応答でラップ、部分結果、既存ファイル・実行の回帰を試験する。
- tool::list は Claude CodeがトップレベルoneOfを捨てるため、単一 object の properties で操作ごとの説明を提供している。operation の git、および action と対象のプロパティを追加する場合も同じ形で保つ。対象 machine/claim 等を引数では指定できない。固定Bから status/history/diff/show、通常・切断後の同じPTY拒否、A/CWDの独立したGitとBの隣接履歴を区別する。既存 smoke_machine_operator_project_read.py は両SDK・4実PTYでこのCLIの狭い範囲と差分を確認している。
- 競合試験は既存 runtime machines/scope/tests/machine_launch/operator_file_publication.rs の A/Bセットアップ、事前のB実応答照合、after_revocation と MCP子のパターンを利用できる。真のB拒否には、固定済みの有効なGitプロジェクトに不正UTF-8名の未追跡ファイルを置いた status（git status -z の実結果を Changes::parse が拒む）、あるいは1MiB超の未追跡一件のdiffを使える。認可済みの呼出しで型付き拒否を一度観測し、直前に停止する同じ経路と区別する。
