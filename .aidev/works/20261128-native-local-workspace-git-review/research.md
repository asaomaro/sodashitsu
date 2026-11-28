# 調査 · 現在のプロジェクトのGit履歴と変更を見比べる

## 調査の問い

- Q1。現行APIの結果、対象の固定、上限は何か。利用者の選択と応答を関連づける場合に何を確認できるか。
- Q2。固定版で履歴・差分・端末を行き来する操作は何か。Rust版の画面と入力処理のどこを再利用できるか。

## 判明した事実

- F1。Linuxの通常ログインに、履歴・コミット差分・変更一覧・作業ツリー差分の四つのPOSTがある。履歴と変更一覧はworkspace UUID、コミット差分はこれに完全なコミットIDと相対パスまたは `null`、作業ツリー差分は `staged` または `unstaged` と相対パスまたは `null` を渡す。bridge資格では使えない。 [HTTP入口](../../../crates/server/src/runtime/http/files/git.rs#L4) [要求の型](../../../crates/workspace-files/src/requests.rs#L12)
- F2。各要求は到着時に認証と現在のPJを内部のバインディングに固定し、開始前と応答前に再確認する。Gitの要求・応答には、利用者が直前に見ていたPJのパスや改訂が入らない。同じworkspace UUIDのPJを付け替えた後の別要求は新PJに対する読取りになりうる。Webと端末版の現行構成には `project_dir` が公開されている。 [バインディング](../../../crates/server/src/runtime/files/inspection.rs#L20) [実行と応答](../../../crates/server/src/runtime/git_history/broker.rs#L525) [Webの構成](../../../web/src/protocol.ts#L62) [Rustの構成](../../../crates/domain/src/model.rs#L28)
- F3。履歴は最大150コミットで、完全ID・親ID・件名・参照名があり、親が返却範囲外の場合もある。マージ差分は第一親、初回コミットは空の状態との比較。変更一覧は最大2000行で、列ごとのGit状態を返す。ステージで削除し同じ名前のファイルを作業ツリーに作り直すと同じパスが2行になり、埋込みリポジトリの未追跡ディレクトリ表示は末尾 `/` になる。未追跡の単一ファイルは本文を返す。必要なGit条件、8秒・2枠・1MiBの標準出力・3MiBのJSON、linked worktree等の制限は現行契約にある。 [応答と制限](../../../docs/workspace-git.md) [履歴とパッチの型](../../../crates/protocol/src/git_history.rs#L114) [変更一覧と差分の型](../../../crates/workspace-files/src/git_worktree.rs#L74)
- F4。固定TS `176b20258b2082fa92b70abebc07e08e3023caef` は、Webの枝・コミット・参照を見てコミットを選び、差分を開く操作、全体・ファイル・作業中・ステージ済みの選択を持つ。狭いWebは機能を切り替える。端末版の上下・Enterは選択、`s` はステージ済み切替、Escは端末復帰に使う。固定版の `expectedFolder` とテキスト履歴の形式はRust側の公開契約とは異なる。 [固定版の利用手順](../../../../sodashitsu-main-live-assistant-agents/docs/workspace-tools.md#ブラウザ版) [固定Webの選択と差分](../../../../sodashitsu-main-live-assistant-agents/packages/web/src/components/WorkspaceView.vue#L250) [固定TUIのコミット選択](../../../../sodashitsu-main-live-assistant-agents/packages/tui/src/modes/WorkspaceDialog.ts#L229)
- F5。Webのモーダルでは、開いたときに内部へフォーカスを移し、TabとShift+Tabを内部に留め、Escapeで閉じる。通常は入口にフォーカスを戻す。端末で直後に作業を続ける場合など、その経路に適した復帰先も選べる。現行SodashitsuではWebにネイティブdialogのファイル画面があり、端末版には実TTYで開閉して入力を復帰する予約・セッション履歴がある。 [W3C APGのキーボード操作](https://www.w3.org/WAI/ARIA/apg/patterns/dialog-modal/#keyboard-interaction) [現行Webのファイル画面](../../../web/src/components/WorkspaceFiles.vue#L73) [現行TUIの履歴と復帰の検証](../20261127-native-local-session-resume-controls/test-result.md)

## 実装アンカー

- A1。Webの認証済み有界HTTPと応答確認は `Client.fileObservation` 周辺。操作画面とファイル編集の状態は `WorkspaceSession.vue` の `fileOps`、`syncFiles`、`beforeUnload`、`canLeave` 周辺。履歴や予約の入口と閉鎖も同じ画面にある。 [HTTPクライアント](../../../web/src/client.ts#L1865) [画面とファイル状態](../../../web/src/components/WorkspaceSession.vue#L361)
- A2。端末版の認証済みHTTPは `Endpoint::request` と `send`、通常の起動で選んだ専用ソケットも `Endpoint` に入る。予約は経路固有のHTTP上限を確保する。 `view/tab.rs` に予約・履歴の画面と入力の出し分けがある。 [端末HTTP](../../../crates/tui/src/connection.rs#L444) [予約の有界HTTP](../../../crates/tui/src/connection/schedules.rs#L377) [端末の画面と入力](../../../crates/tui/src/view/tab.rs#L575)
- A3。Rustの応答の内側は `History::from_value`、`CommitDiff::from_value`、`Changes::from_value`、`WorktreeDiff::from_value` を利用できる。公開HTTPの外側の `version`、workspace、コミットID、差分モードは各 `encode` で確認する。 [履歴](../../../crates/protocol/src/git_history.rs#L126) [コミット差分](../../../crates/protocol/src/git_diff.rs#L113) [作業ツリー](../../../crates/workspace-files/src/git_worktree.rs#L194)
- A4。配布サーバー、実Gitのマージ・部分PJ・変更・読取り後の状態比較は `scripts/smoke_git_history.py` が前提例になる。配布ブラウザーと通常端末版を実操作する先行workには、再接続と端末復帰を観測する手順がある。 [実Gitの検証](../../../scripts/smoke_git_history.py) [実ブラウザーと実TTY](../20261127-native-local-schedule-controls/test-result.md)

## 設計への申し送り

- 現在の接続・ワークスペース・PJ・端末のrunと、閲覧を開いた回および選択した項目を照合する。PJ変更を取りこぼした旧要求を新PJの結果として表示する経路を実画面で試す。サーバーが各要求内で固定する範囲と、クライアントが画面操作をまたいで確認できる範囲を記録する。既存ファイル編集の破棄・保存の判断をGit画面に持ち込まない。
- 差分や件名は文字として描き、上限内でも長い結果をスクロールできる形を選ぶ。履歴の親が範囲外なら表示されているコミットに付け替えない。ステージ済みの削除と同名の未追跡行をそれぞれ選べるようにし、末尾 `/` の項目を単一ファイルのパスとして送らない。
