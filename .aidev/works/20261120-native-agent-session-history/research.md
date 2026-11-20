# 調査 · 過去のエージェント会話の検索と再開

## 調査の問い

1. 保存済み会話の列挙、見出し、検索と再開を固定TypeScript版がどう処理しているか。
2. 現行Rustにある記録の探索・読み取り、選択中のSSHとログイン、実PTY起動をどこから共有できるか。
3. 読み取りと起動で、選んだ記録・作業先・接続のどの識別をどの時点まで確かめられるか。

## 判明した事実

TypeScriptの参照版は `176b20258b2082fa92b70abebc07e08e3023caef`。対象はその版のClaude CodeとCodexの実記録と起動経路。

- `packages/server/src/conversation/ConversationService.ts:218-312` の `sessions` は、更新時刻降順、種類とIDの重複排除、最大300件の先頭128KiBを使う。初回ユーザー発言の空白を畳み、先頭150 UTF-16単位を見出しにする。記録のcwdは最大4096単位、見出しを得られない場合はIDの先頭8文字。種類、見出し、cwd、IDを検索する。キャッシュは5秒、件数の既定100と最大200は `packages/protocol/src/conversation.ts:36-44` にある。
- `packages/server/src/conversation/ConversationService.test.ts:100-119` は「動画を作る」「/work/test」の検索とClaudeのリンク、Codexのリンクが拒否されることを扱う。 `packages/server/src/agent/codexSession.ts:142-166` は日時階層とrollout名の新しい順の読み取り。
- `packages/web/src/dashboard/PastSessions.vue:33-64` と `packages/tui/src/modes/ConversationDialog.ts:156-199` は、現在の接続で一覧を探し、別ペインで再開する。Webは記録のcwdを分割の作業ディレクトリー候補にする。 `docs/agent-conversation.md:31-35` は設定済みPJが優先されることを説明する。
- `packages/server/src/surface/methods/conversation.ts` の `agent.resume` は、先に種類・IDによる記録探索を呼ぶ。 `packages/server/src/agent/conversationResume.ts:3-17` の逐語引数はClaudeが `--resume ID`、Codexが `resume ID --cd CWD`。 `packages/server/src/agent/AgentStarter.ts:64-132` はペインと前面のシェルを照合し、別処理が割り込んだ場合に再照合する。
- Rustの `crates/agent-usage/src/source.rs` の `Search` は512ディレクトリー、5,000名前と現行利用状況向けの累積4MiBを管理する。`Record::open` と `Record::still_named` は所有者・単一リンク・メタデータ・ディレクトリー識別と、読取り前後にその名前を照合する。 `source/codex.rs` は既存の日時部品、ファイル名、先頭最大64KiBの実IDの照合を既に使う。
- `crates/server/src/runtime/agent_usage.rs` の `Broker` は `OperationPool`、取消後の実処理の完了、終了時の枠回収を持つ。現会話の `BindingScope` は現runの報告依存であるため、過去会話一覧に転用できるのはI/Oの所有と公開の機構。 `crates/server/src/runtime/lifecycle.rs:280` の `ConnectionGrant` は通常認証のWSとBの物理アタッチ状態を同期処理に結べる。
- `crates/tasks/src/file.rs` の `InitialLaunch::interactive`、`revalidate`、`verify_before_spawn` は固定エンジン実行ファイルと実ディレクトリーを結びつける。 `crates/server/src/runtime/panes/operator_jobs.rs:136-200` は新しいペインの保存、起動、導入と、中断時の孤立プロセスの回収を所有する。 `crates/domain/src/task_operations.rs` の `plan_task_pane` は基準ペインから指定PJの新規ペインを計画し、 `panes/source.rs` の `observe_workspace` は作業先の版を確かめられる。

## 実現性 / 影響範囲

一覧で300件を取り扱う際、128KiBの窓を逐次読み、公開項目だけを保持すれば、全ファイル内容をメモリに持つ必要は無い。現在の利用状況の4MiB枠とヘッダー取得の物理確認を分けて扱える。過去の記録は現行runの報告を必要としない。WS選択とサーバー側の記録検査で対象を固定し、起動側で別途ワークスペースと作業ディレクトリーを照合する。切断後に確認できる結果は新しいペインの現在のrunと既存の構造配信から得られる。

## 実装アンカー

- 発話入力の共通形は `crates/agent-usage/src/conversation.rs` の `record`。OSのパスと検証済みファイルは同 `source.rs` の `record_metadata`、`open_record`、`Record`。
- Codexの日付候補は `source/codex.rs` の `date_component`、`uuid_name`、`read_candidate`。Claudeのプロジェクト列挙と収集は `source/claude.rs` の `latest`。
- 新規の通常WSメソッドと、読取り中も接続を処理する応答待ちの形は `crates/server/src/runtime/ws.rs` と `ws/conversation.rs` にある。ユーザーの選択する機械の物理スコープは `runtime/machines/scope.rs` と `runtime/machines/proxy/websocket.rs` が担う。
- ペインの保存から実PTYの所有は `runtime/panes/operator_jobs.rs::execute` と `::reserve_operator_pane`、実ディレクトリー確認は `crates/tasks/src/file.rs::InitialLaunch`、起動境界は `runtime/panes/owner.rs`。

## 設計への申し送り

一覧はサーバーごとのスナップショットとして扱える。検索結果のcwdは利用者への表示に使い、起動の承認は現在の作業先・ディレクトリーの物理検査と独立に行う。記録を見つけただけで起動の確定にならない。現行runを対象にする本文読取りと、過去の会話を選ぶ履歴で権限の前提が異なる。Rust版のUIがこの履歴を利用する作業は親計画のT9・T13にある。
