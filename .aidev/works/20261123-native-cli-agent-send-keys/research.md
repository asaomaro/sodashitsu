# 事前調査 · 配布CLIから現在のエージェントにキーを送る

固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` とRust着手点 `77992246` のソースを確認した。

## A1 固定CLIとキーの規則

`packages/cli/src/commands/agent.ts:344` は現在のターゲットを指定し、解決時のinstanceを入力の条件にする。 `packages/cli/src/selfGuard.ts` の既存の自己指定対策は呼出し元の同一端末への書込みを避ける。Rust側では `crates/sodactl/src/pane_invocation.rs::linux::{scope,call}` に、同じOS利用者からの既存のソケットとcapabilityで現在のペイン・runを確認する読取りがある。送信に使う資格は通常管理のものとする。 `packages/server/src/panesocket/paneSocket.integration.test.ts:351` で通常の `agent.send_keys` を呼出し元ソケットへ載せないことを確かめている。 `packages/protocol/src/messages.ts:1210` が1〜256キーを受け、 `packages/server/src/surface/methods/agent.ts:154` は全キーを先に検証し、実際の端末モードと同じinstanceを使って一列として書き込む。

`packages/server/src/agent/agentInput.ts:85–174` が名前、F1–F12、修飾、1文字、アプリケーションカーソルのバイト列を規定している。 `packages/cli/src/agentPrompt.integration.test.ts:163` は実PTYで Escape、Up、Ctrl-C の順とバイトを確認する。Rustの `crates/terminal/src/view.rs::application_cursor_keys` は現在のPTYのカーソルモードを示す。 `crates/tui/src/input.rs::Action::encode` は受信した端末用エスケープ列を指定の端末モードに合わせる既存のTUI処理であり、名前や組合せの検証は行わない。

## A2 通常接続と現在の対象

`crates/sodactl/src/graph_reads.rs` は既存の通常WebSocketから `graph_read` を呼び、固定形式のローカルのワークスペース・ペイン・runを検証する。グラフのagent表示は報告済みの種類で、物理観測から同定したinstance UUIDではない（`crates/server/src/runtime/panes/graph.rs`）。 `crates/sodactl/src/agent_read.rs` の `/api/v1/agents/observe` はワークスペース、ペイン、runを照合し、`crates/agent-observation/src/model.rs::Reply` の現在のinstance UUID・種類・観測期限を返す。 `crates/management-client/src/lib.rs::{Socket,CallError}` は通常の管理開始、サイズ上限、送信前と送信後の失敗を区別する。Rustでは `crates/sodactl/src/main.rs::handle_result` が標準エラーをJSON化し、既存の入力エラーは終了2、認証失敗は3である。

## A3 PTYの所有と実書込みの境界

`runtime/lifecycle.rs::ConnectionGrant` は物理接続とその認証を検査し、非同期で待たない公開まで資格を保持する。 `runtime/panes/mod.rs::{observe_agent,binding_scope}` が現行のSourceとPTYのrunを照合する。 `runtime/panes/work_binding.rs::BindingScope::publish_run` は既存の順でSource、資格、runの終端をロックし、現在の実行に対する非ブロッキング操作を受理する。

`runtime/agents/binding.rs::{bind,bind_held}` と `runtime/agents/resources.rs` の観測が現在のエージェントと実プロセスを同定する。前面に実入力を行う場合の `bind_held` は実行イメージも保持する。呼出し側が開始・結果と実書込みで通常接続を再照合する。 `crates/agent-observation/src/tracker.rs::actor_of` は同じinstance、種類と現在の撮影期限でのみピンを返す。 `runtime/panes/owner/observation.rs::{PinnedActor,idle_actor}` は画面の判定、前面・イメージを既存の通常promptに用いる。キー送信は承認待ちや割込みにも使うため、同じ前面の個体とイメージは照合し、待機画面の条件はpromptの入口に保持する。

`runtime/panes/owner.rs` は現在の入力ゲート、端末モード、実イメージの再確認をもとに現在のPTYへ送る。 `crates/pty/src/linux/mod.rs::try_write_split_tracked_when` は第2部を空にすると一列の追跡入力になり、渡された同期の権限内で実書込みを行える。 `guard_unwritten_output` は読取りと適用済み出力の同一性を記録する。 `crates/pty/src/linux/io.rs::write_ready` は最初の物理書込み直前に同じ出力世代をロックし、PTY masterの `ioctl_fionread` でカーネルに未読出力がない場合だけ許す。制御列のみでも新しい読取り世代になる。既存の `output_stamp_rejects_contention_unread_kernel_output_and_stale_consumed_output` も未読出力を観測する。 `crates/pty/src/model.rs::InputWrite` は完全、部分、未書込み、結果不明を区別する。既存の実PTYと資格失効の試験には、同期の受理を保留して状態の差し替えを観測する入口がある。
