# 調査 · Claude Code の同じ場所への分岐

## 調べた点

- 固定TypeScriptの同一フォルダの起動順、再確認、失敗時に残るものを確認した。参照は `176b20258b2082fa92b70abebc07e08e3023caef`。
- Rust側で現在の会話、実際の作業場所、通常WebSocketの資格、子のPTY、起動の終結をどこまで既存型で扱えるかを調べた。

## 判明した事実

- TypeScriptの `surface/methods/agentFork.ts` の二つの入口は通常の認証を使う。pane socketや自動親子登録には通さない。起動元は `agent/agentFork.ts` の `checkForkable` と `forkArgs` が確認し、元の記録のUUIDを固定の引数 `--resume <UUID> --fork-session` にする。名前の候補も同じファイルに定義がある。
- `agent/AgentForkRunner.ts` の `forkLocked` は、分割後に現在場所を照合し、シェルの前面と出力の静止を待つ。元の同じエージェントが会話を切り替えた場合は新しい会話を使い、別のエージェント・会話の消失・場所の不一致・起動入力前の失敗では子を閉じる。シェル待ちの期限と起動後の検知失敗では子を残す。元の端末は操作しない。
- 固定TypeScriptの `docs/agent-fork.md` はClaude Codeに加えCodex・Muse Code・GitHub Copilot CLIを扱う。後者は同じ引数で起動できず、MuseとCopilotは専用の会話分岐APIから新しいIDを取得する。現在の作業ではClaude Codeの共通入口と同一場所の契約を先に確定する。
- Rustの `crates/server/src/runtime/ws/history.rs` の `start` は通常接続から読み取りと再開を別タスクとして待つ。 `operator_requests/resume.rs` の `Broker::resume` は接続・実行・領域の世代と期限を点検し、有限な起動枠を取る。 `panes/operator_jobs.rs` が保存・起動・同期を分け、入力の進行を確保する。再開は既存履歴の指定IDを読み取るため、元のペインで報告された会話に限る分岐と入口を分ける。
- `panes/hub.rs` の `Slot` が現行run、報告と失効ゲートを持つ。 `crates/protocol/src/agent_report.rs` の `Reports::parent` と `changes_parent` は現行の受理済み報告と変更を識別する。 `panes/mod.rs` の `conversation_scope` は現行runに束縛された読み取りのうち既存で使われる入口。会話のUUIDをクライアントの要求に書く必要はない。
- `crates/pty/src/linux/observation.rs` の `ObservationProbe::working_directory` は前面のプロセスグループのディレクトリを有限時間で読み、前面が同じままか確認する。 `panes/graph_worktrees.rs` の `Target::directory` は表示用途のためにOSC7と設定の場所へ落ちる。分岐の起動場所を決めるときは、前面の証明を確保し、表示用の代替を使用しない。 `crates/tasks/src/file.rs` の `InitialLaunch::interactive` は実行ファイルとディレクトリを固定し、 `panes/owner.rs` の `spawn_inner` が実際の起動で名前と実体を確認する。
- Rustの `panes/current_split.rs` の `split_current` はrunの認証を利用するが、分割の場所に固定プロジェクトを選ぶ場合があり、自動親子候補も必ず残す。この関数を分岐の入口として呼ぶと両方の契約が変わる。共通の `Edit::SplitPane` と既存のPTY所有者を利用する余地はある。

## 影響範囲と実装アンカー

- A1。通常管理WSの有限な操作。 `ws/history.rs` の受付、切断での失効と結果配送。 `runtime/lifecycle.rs` の通常管理の資格。
- A2。 `panes/hub.rs` の `Slot::active_run`、 `Slot::revoke_report`、 `panes/agent_jobs.rs` の現在観測の経路と `ObservationProbe::working_directory`。
- A3。 `panes/topology.rs` と `panes/operator_jobs.rs` の位相の分け方、 `crates/tasks/src/file.rs` の `InitialLaunch::resume` の固定引数と実行ファイルの選定。引数を入力する経路と初期プロセスで起動する経路は、利用者のシェルが残るかを含めて設計で選ぶ。
- A4。 `panes/tests/agent_resume_ws.rs` の実PTY・管理接続・固定実行ファイル、 `panes/tests/agent_reports.rs` の受理済みフック。実Claude Codeの使用状況とこのフィクスチャによる起動確認を分ける。

## 設計に引き継ぐ点

- 検証の途中で会話を切り替える場合と、古い確認後に元のrunを入れ替える場合の時間窓を分ける。公開前の再確認の時点を明記する。
- フックが報告した現行ID、同じ前面の証明、固定した作業ディレクトリの実体を別々に読む。選択中の別のペインや表示用の場所を利用しない。
- TypeScriptの準備待ちとシェル復帰の挙動を維持できる形を設計で比較する。検知・進捗の配信は、後続のCLI/UIが同じ操作の結果を追える単位を定める。
