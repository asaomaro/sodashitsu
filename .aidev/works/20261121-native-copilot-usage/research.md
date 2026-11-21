# 調査 · GitHub Copilot CLIのペイン別利用状況

## 調査の問い

- 固定のイベントを一度ずつ読み、Copilotの表示値へ変換する規則は何か。
- 現在runと同じ実行先の記録を、ローカルと機器接続でどう読めるか。
- 大きな記録・追記途中と物理ファイル交換を見分ける既存境界はどこか。

## 判明した事実

固定TypeScript版 176b20258b2082fa92b70abebc07e08e3023caef。

- `packages/server/src/usage/copilotEvents.ts:16–19,43–52,58–103,106–138`。4MiBずつ、1行1MiB、ファイル生涯累計512MiB。EOFの途中行は位置を進めず、追加後に一度だけ採用する。長い行を捨てる途中で改行した場合、直後の有効行がchunkをまたいでも次の取り込みに残す。末尾が途中というだけでは `scanning` にしない。ファイルinodeの交換またはサイズ縮小で集計を初期化する。根と実体の検証 `copilotAdapter.ts:86–130`。
- `copilotEvents.ts:141–185`。先頭256 Bの型候補で会話・モデルスナップショットをJSONとして解かない。解いた後にも厳密なイベント型を確認する。記録のinput/output必須。input全体にはcacheRead/cacheWriteを含むため、通常入力は `max(0,input-cacheRead-cacheWrite)`。推論は別欄、total = input + output + cacheRead + cacheWrite。モデル名は安全な文字列。最後の利用行のinput全体とmaxPromptTokensがcontext。checkpointのプレミアム累計は最後の有効値。
- `copilotAdapter.ts:39–69`。1以上の記録で結果を出す。AIクレジットはsum(totalNanoAiu)/10^9のAIC。USDと換算しない。アカウント枠は会話記録に無い。取得時刻は最後に有効な最新行のtimestamp（取れなければ現在）。context比率は100%を上限に、小数一桁へ丸める。 `scanning` と `updatesStopped` は区別し、後者は `partial` も立つ。
- `copilotEvents.test.ts:53–176` に個々の境界の具体データ、同:177以降にルートのリンクケース。
- Rustの `crates/agent-usage/src/source/{copilot,conversation}.rs::visit/matching_header/revision` は所有者、正確なUUIDと固定名、開いたFDの世代、リンク・カーソルを確認する。 `crate::READ_BYTES` は4MiB、 `MAX_LINE_BYTES` は1MiB。 `persist::file::Metadata` の `Identity` はdevice/inode。 `BoundedFile::read_window_stable` は前後のmetadataを比較し、同一操作中の変更を拒む。 `Search::window` は同一探索の合計を制限する。
- `runtime::agent_usage::Broker::read/read_record/run` が2物理読取りと期限を管理し、所有するrun/report/connectionが変われば返却面を閉じる。 `runtime::http::agents::usage`、機器の `dispatch` を使う。新しいバックグラウンドpollは発生しない構成が既存経路に一致する。キャッシュ候補は実行先の `Sources` 内でセッションの状態を有限数持ち、FDを保持せず、異なる利用者scopeを許可へ昇格させない。実体と変更の照合でキャッシュを使う。連続した追記と同サイズのメタデータ変更は異なる。必要ならrevisionの先頭＋末尾確認を使う。
- Native `crates/protocol/src/agent_usage.rs::Usage` はClaudeのtranscriptとCodexのcumulativeを別variantでエンコードする。Copilotの記録値はtranscriptの別variantで文書化を行い、既存2種のwireキーを保存。既定のMAX_TOKENSと `Model`、 `ContextTokens` を使う。AICの契約は単位とナノ量か正確な小数のどちらを共有するかを設計で決める。
- Vueの会話とダッシュボードは親のT9/T13。既存のWS/RESTの利用状況取得を配布バイナリで先に検証する。

- 一般の機器HTTPでは `crates/server/src/runtime/bridge/dispatch.rs::path_allowed` の一覧に利用状況経路は含まれず、 `runtime/http/agents.rs::usage` も機器actorを拒否する。 `scripts/smoke_machine_bridge.py` がその拒否を検証する。現在の機器WSの同型操作は `runtime/ws/conversation.rs::start/deliver` がworkの現在scopeを取得して実行先で読み、同一run・報告・接続の中で返信する。 `BindingScope::publish_report` が公開の境界。

## 影響範囲と実現性

対象は記録の集計、既存の公開利用状況、現在機器WSの読み取り。値はBを含む実行先だけがファイルから採る。現在の会話本文、利用状況、機器選択を同じ参照で比較できる。A/Bに実アカウントを作らず、固定版の実記録形式と隔離実OpenSSHで検証できる。

## 実装アンカー

- A1 · `crates/agent-usage/src/source/copilot.rs::{visit,matching_header}` と `source/conversation.rs::revision`。 `crates/persist/src/file.rs::BoundedFile::read_window_stable`。
- A2 · 新しい集計の起点は `crates/agent-usage/src/lib.rs::{READ_BYTES,MAX_LINE_BYTES,parse_line}` と、固定版 `copilotEvents.ts::{refresh,consumeChunk,line}`。
- A3 · `crates/protocol/src/agent_usage.rs::{Usage,Reading,Tokens,ContextTokens}`。
- A4 · `crates/server/src/runtime/agent_usage.rs::Broker`、 `runtime/http/agents.rs::usage`、 `runtime/ws/conversation.rs` と `runtime/panes/work_binding.rs::BindingScope::publish_report`。
- A5 · `scripts/smoke_agent_copilot_conversation.py` と `scripts/smoke_pane_invocation.py`、 `scripts/smoke_machine_bridge.py`。

## 設計への申し送り

集計状態には数字・有限の型・位置だけを残す。ファイルの実体と完結境界を各読取りで検証し、ファイルの入替え時に旧数字を公開しない。機器では通常の現在WSを使い、汎用HTTPからの機器actorの拒否を保つ。CopilotのAICは数値と単位を公開し、内部ではナノ単位で保持する。
