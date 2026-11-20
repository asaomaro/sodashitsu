# 調査メモ · 長時間待機からの追加入力

現在の仕事の後に、長時間待機したClaude Code、次にCodexの公式Stopを別workとして扱う候補。実画面の観測は事実上の追加条件として使い、報告された現行会話、元の担当、保持ログイン、実SSHの認可を引き継ぐ。

- 現行経路 `operator_requests/machine/followup.rs::Followup::run` は3秒ごとに操作元の `panes/prompt_input.rs::prompt_agent` を読む。公式待機が現在のときだけBに `TakePrompt` を送り、一回取得して同じrunのファイル・PTYへ送る。`crates/protocol/src/agent_report.rs::Reports` は15秒で期限切れにする。手入力、UserPromptSubmit、新しい会話や終了で報告を消す。`REGISTER_TIME` は10分。
- 長く待ったときにも「以前の公式通知と同じ会話である候補」を保持できる。これを新しい通知と扱わず、現在の実行・前面・空欄の物理照合に進む入力にする。消費済み世代と手入力は候補を失効させる。次の正常な公式通知は新しい世代になる。
- 観測の既存基盤 `runtime/panes/mod.rs::Hub::agent_context/observe_agent` と `runtime/agents/{binding,resources}.rs` は、所有run・現在のPJ世代・最大2つの物理ワーカー・期限と最終画面世代の検証を持つ。通常の `Context::bind` は `auth.verify_session` でログインを更新するため、保持ログインのポーリングにはそのまま使わない。現在の `Scope::check_held` のように、本体の所有者確認を読み取る内部経路が必要。既存の通常HTTP観測は同じまま維持する。`actual_machine_launch_delivers_sequential_followups_on_new_waiting_reports` はログイン最終時刻の不変を検査する。
- タイマーを増やさず既存3秒間隔を使い、公式候補がある現在の登録だけで有界な物理観測を行う。Bから依頼を取得する前、本文を書き始める前、Enterの直前で、それぞれに適した現行確認をする。本文を送った後は入力欄が空でなくなるので、Enterでは手入力/会話変更の既存ガードと前面・認可・期限を確かめる。推定時と操作時の前面の結合には `ObservationProbe::foreground` と既存のTrackerのrun/agent/processの関連付けを再利用できるか検討する。
- Codex 0.166.0の隔離試行で、両SDKの実runからSessionStart、UserPromptSubmit、Stopが発生し、Stopのstop_hook_active=falseを観測した。CodexのStopは終了0でJSONを要求する。通常利用時は既存のCodexのフック信頼設定を使う。 [Codexフック](https://learn.chatgpt.com/docs/hooks#stop)

旧版の配布用バイナリ `9bffa30` の隔離実行では、両SDKの実Claude Codeで公式idle_promptを観測し、両方の発火を待ってさらに17秒置いてから指示を登録した。12秒の観測窓でモデルへの入力は発生せず、両方とも同じ指示IDでqueuedのままだった。検証入口は `/tmp/soda-native-machine-operator-ready-draft/claude_long_idle_baseline.py`、出力は同 `claude-long-idle-baseline.log`。

公式通知の17秒後に現在画面を取得した。両実Claude Codeの同じrunでは、カーソル列2、二本の罫線、記号直後のU+00A0と、ナビゲーションの付かない「⏵⏵ auto mode on (shift+tab to cycle)」が表示された。直後に前面Claude Codeを観測したが、採用済みの画面判定は当該フッターでUnknownを返した。調査用の保持認証経路でも同じUnknownになり、待機世代候補の保持だけでは指示が届かなかった。 [Claudeの画面判定](../../../crates/agent-observation/src/detect.rs) [実画面の先行検証](../20261120-native-machine-operator-live-ready-screen/test-result.md)
