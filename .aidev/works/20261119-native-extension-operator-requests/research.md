# 調査 — 拡張から操作元に起動を依頼する

## 現行の利用経路

旧版の `/workspaces/sodashitsu/docs/plugin-agents.md` を機能の一覧として確認した。アプリが動くPCをB、操舵室を提供する操作元PCをAとした場合、BのアプリはBの指示ファイルを使い、Aの利用者が確認してAでClaude CodeまたはCodexを起動する。Bには担当のCLIを要求しない。拡張の同一依頼は一件にまとめ、起動の要求と結果を分離する。追加指示は、別名のファイルの一回分を後から扱う機能である。現在の契約、利用権限と対象はRust側の所有者で決める。

## 実装アンカー

| 対象 | 現行実装と使える境界 |
| --- | --- |
| 拡張の権限と対象 | `crates/server/src/runtime/tasks/targets.rs` の `with_binding` と `with_target` は稼働中の拡張・`agent-start`・現在のSource・アプリinstanceの版を同時に確認する。 `apps/targets.rs::instance_binding` が現在のワークスペース・ペイン・明示projectを取得する。 |
| 受理と同一性 | `crates/server/src/runtime/tasks/prepare.rs` は先に枠を確定し、IOの前後で対象を照合する。同じ現在対象と相対パスの処理をまとめ、違うkindの競合を伝える。 `tasks/mod.rs::sweep` が期限と失効を扱う。 |
| 指示ファイル | `crates/tasks/src/file.rs::Prepared::open` は同じ環境での起動向けに先に実行体を探し、内容を直接argvへ変換する。 `crates/workspace-files/src/fs.rs::read_bounded` は、実行体の有無と独立にrootの固定、ファイルの実体・名前の再照合、UTF-8と容量、リンク拒否を扱う。`project_instance` で設定名・inodeに加えてファイルシステムの識別を得られる。 `.soda` 配下は相対入力として使え、Git管理領域と一時領域は除外される。 |
| 利用者の起動依頼 | `runtime/operator_requests/{records,launch}.rs` と `http/work/operator.rs` は通常ログインからの現行PTY runを取り、WSと同じ利用権限で引受・拒否を扱う。既存のoriginはユーザーが指定する生きた端末を要求する。追加ビューやアプリの起動依頼では、拡張世代とアプリinstanceの版が主体になる。 |
| SSH経由の操作 | `runtime/bridge/dispatch.rs::path_allowed` が型・経路を許可リストで絞る。 `runtime/bridge/realm.rs::Actor` はブリッジの寿命を持つ。現在ローカル限定の起動APIは許可されておらず、ブラウザー側の通常WSとSSHの資格は別に扱う必要がある。 |
| SDKと実接続 | Rustは `crates/extension-sdk/src/task.rs`、Nodeは `packages/extension-sdk/src/task.mjs` の現在の型付き入口を通す。 `runtime/tasks/hub_tests.rs` と `stdio_fixture.py` は実拡張プロセスからの有効化・権限・NDJSON・実PTYを確認する基盤がある。 |

## 設計で決めること

Bで利用者が閲覧する一覧、拡張作者が読む状態、後続のAから取得する承認済みデータで許される情報を個別に定義する。Bのプロジェクトとファイルは受理した時点に固定し、Aへの経路の選択と各環境の絶対パスを発行元に任せない。ローカル起動と同じ仕事の権限・上限を再利用する方法を決める。SSHの実行、追加指示、AからBのアプリへの操作は別の端点として後続で実際につなぐ。
