# T8.14 · エージェント指示予約の接続調査

- 固定参照176b20258b2082fa92b70abebc07e08e3023caefの `packages/server/src/composeServer.ts:795` は起動済みSchedulerのworkerから現行 `agent.prompt` へ本文、pane IDと中断signalを渡す。保存時に対象paneの存在を確認する。 `surface/methods/agent.ts:105` は送信時に同じエージェントを確認し、承認待ちを拒否してpaneのペーストモードと遅延Enterを使う。成功の記録は送信であり、モデルが作業を完了した状態と区別する。
- Rustの `sodashitsu-schedules::Action::Agent` と `Completion::AgentSent` を再利用する。コマンド実行と同じ保存、割当、復元、上限、UUID、WSのrevisionを使う。実行ごとのキャンセルは他予約の保存から独立させる。端末別リマインダーは固定元で別の実行種として扱われており、親台帳の残りに記録する。
- `runtime/panes/prompt_input.rs` は現行のrun、公式報告のengine/session、待機generation、ptyの有界な前面確認と二段書込を持つ。 `runtime/panes/operator_jobs.rs::operator_location_slot` はスナップショットのworkspace/tab/pane/runを照合し、通常のペインにも適用できる。 `runtime/panes/owner.rs::BindingRun` が実runの停止と送信ゲートを提供する。
- 現行 `PromptScope` は機械のPinとローカルCallerGrantを所有する。スケジューラーは対話ログインの期限から独立したサーバー内の所有者なので、受理・保存済みの予約実行、停止・期限、実ペインを結ぶ専用の型付き認可を既存Scopeに追加する候補。外部や別資格で製品経路へ直接渡せるシークレットを作らない。
- `runtime/agents/binding.rs::Context` の画面観測は `bind_held` のCallerGrantと、2つの既存の物理確認枠を持つ。予約には同じScope付き観測を追加する候補。既存のA/B向け別マシン認可と入力ガードを維持する。現行の公式報告対応はClaude Code/Codex。その他エンジンは上位のT8.08と対応範囲を照合する。
- 任意本文のペースト変換は旧版AgentPromptで単体テストされた現行ルールを読んでから決める。Rustの二部書込は保存済みrun以外の早期状態、本文前の失効は未送信、本文後の失効ではEnterなしを実PTYから検証する。二度送らず、すでに実行中だったIDを新起動で中断とする。
- 固定元 `packages/server/src/agent/agentInput.ts::pastePayload` は貼り付けモードで二重・入れ子の終了マーカーを繰り返し除き、1秒後にEnterを送る。Rustの `panes/owner.rs::PromptVerification::finish` も既にモードと1秒の送信間隔を持つ。現在はステージ済みの短いファイル名指示を想定した8192バイト上限で、`pty/src/linux/mod.rs::try_write_split_tracked_when` も端末の既定chunk上限8192バイトを使う。予約コアの16KiBをそのまま扱うため、有界な分割入力での拡張を検討する。通常の端末入力や画面出力の上限まで広げる必要はない。
- `Context::bind_with` と `Target::with_current` は同じSourceからworkspace世代と対象paneの型を照合する。予約からは保存済みIDと寿命に限定した認可を注入し、外部HTTP用の `Target::is_local_session` は通常ログインの意味を維持する。 `Admission::start` の物理2枠を予約でも共有し、通常のPTy確認を迂回しない。
- コマンドの型に出力を重ねず、`InputWrite::{Written,Unwritten,...}` を予約の `Completion::AgentSent`、拒否、配送未確定へ結ぶ。一部書込後の誤再送を避けるため、未確定をJSONで区別するか検討する。空欄の待機を消費した後に失効した指示は復元時に同じ実行を再配送しない。
- `Target::is_local_session` は通常ログインのレポート読み取りを判定している。予約主体を追加する場合、内部の入力用観測では `for_input` を使い、通常ログインのレポート読み取り権限は得ない。
- `State::prompt_slot` はremote operatorの固定会話を守るため、そのrunで会話が切り替わった印 `slot.prompt_session_changed` を拒否する。予約は割当時点の最新会話を固定し、その後の切替を拒否する。/clear 後の新規割当を、既に固定されたrunの途中切替と同じ扱いにしない。
- 実機能試験で `scripts/smoke_machine_operator_real_input.py` のloopbackモデルのストリーム・公式フック信頼の隔離済み手順を使える。既存の実Codex/Claude起動を再利用して対象ローカルAの予約RESTから現在のペインに送るか、同じwrapperを直接ローカルpaneに起動する。製品の通常ログインと正規フックを通す。
