# 調査 — 担当MCPで既存ファイルの編集を扱う

## 調査の問い

- MCPとCLIで、固定先、編集票、版、状態と保存枠をどこで共有できるか。
- Aの公開時に認可が失効した場合、Bで開始した保存をどう観測できるか。
- 本文の最大値をJSONで運ぶとき、現在のフレーム上限は足りるか。

## 判明した事実

- CLIは `project_read.rs` の `Query::Edit` から既存のソケット接続・認可を使う。保存要求の送信後のフレーム欠落は `outcome_unknown` になり、読み取り・照会では通常の通信失敗になる。応答のファイル・票・保存済みの本文版は `pane_edit::Reply::matches` で確認する。 [CLI](../../../crates/sodactl/src/project_read.rs) [編集フレーム](../../../crates/workspace-files/src/pane_edit.rs)
- Aで保持するログイン、SSH回線、起動中のrunと依頼IDは `Access::edit` がBへの要求を組み立てる時に使う。署名済みの登録から対象を選び、同じ枠を物理中継の終了まで保持する。Aの公開時に `Access::publish_project` を使うのは現在の観測・Git・execで、編集は個別チェックとrunだけを使う。 [認可と編集](../../../crates/server/src/runtime/operator_requests/project_read.rs) [ソケット応答](../../../crates/server/src/runtime/pane_invocation/project_read.rs)
- `actual_operator_edit_relay_tracks_unsent_and_lost_save_replies` は、Bへ未送信の場合と、Bで受付後に応答が失われた場合を別々の治具で再現する。後者では、同じ票が保存済みになり、ディスクが更新される。既存のファイル公開試験は初回書き込み前と1バイト送信後の認可失効を再現できる。 [既存の中継試験](../../../crates/server/src/runtime/machines/scope/tests/machine_launch.rs) [ソケット治具](../../../crates/server/src/runtime/machines/scope/tests/machine_launch/operator_file_publication.rs)
- `Text` の本文上限はデコード後512 KiB。U+001Bを並べた有効値はJSONで3 MiBになる。既存の編集上限は3 MiB + 16 KiB。MCP入力は128 KiB、出力は6 MiB + 64 KiBで、NDJSONのバッファは読み取った分だけ増える。 [ファイル上限](../../../crates/workspace-files/src/limits.rs) [MCP](../../../crates/sodactl/src/work_mcp.rs) [NDJSON](../../../crates/extension-host/src/lines.rs)

## 影響範囲と実装アンカー

- Aの `pane_invocation::project_read::serve` は編集のCLIとMCPからの実応答が合流する位置。保存の開始前・開始後は今の中継結果が識別する。
- `work_mcp::Session::handle` と `tool::operation` はフレーム制限と相関、組み合わせ別の引数検査を行う。編集は `Query::Edit` で共通の交換へ渡せる。
- `scripts/smoke_machine_operator_project_read.py` に両SDK・4実PTYのA/B fixtureがあり、CLIで現行の最大本文を検証している。 [実SSHスモーク](../../../scripts/smoke_machine_operator_project_read.py)

## 設計への申し送り

- Aから結果が出せる条件とBで保存が確定する条件を個別に検証する。MCPは応答喪失で操作を再送せず、現在の資格で同じ票を照会する。
- 入力全体に有限の上限を設けたうえで、128 KiBを超える非保存フレームはディスパッチ前に拒否する。保存でも既存の編集本文・パス型を適用する。UI統合はこの作業にない。
