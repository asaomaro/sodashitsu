# 追加入力の待機を長く維持するための調査

2026-11-20、既存の実OpenSSH・両SDK・実PTYの治具を使い、インストール済みClaude Code 2.1.319とCodex CLI 0.166.0の端末を各2件観測した。各ペインは別の私用HOMEとループバックのモデルを使った。初回の固定指示は四件ともモデルへ到達した。

- RustはClaude Codeの公式idle_promptを15秒だけ使う。待機の世代は消費し、手入力、同じ会話のUserPromptSubmit、新しい会話と終了で失効する。登録自体は10分。接続を保持する追加入力の既存ループは3秒間隔。 [報告](../../../crates/protocol/src/agent_report.rs) [追加入力](../../../crates/server/src/runtime/operator_requests/machine/followup.rs) [Claude Codeの通知](https://code.claude.com/docs/en/hooks#notification)
- TypeScriptではAgentMonitorが現在の前面を確かめ、表示判定をAgentTrackerへ渡す。WorkAgentLauncherは同じインスタンスのidleを依頼取得と物理入力の両方で要求する。Claudeの既存ルールは現行入力欄とブロッカー除外を扱う。Codexの一般表示向けルールにはタイトルの推論があり、自動入力の根拠にそのまま用いず、現行の入力欄を確かめる必要がある。 [前面と表示](/workspaces/sodashitsu/packages/server/src/agent/AgentMonitor.ts:204) [入力の再照合](/workspaces/sodashitsu/packages/server/src/work/WorkAgentLauncher.ts:274) [Claudeルール](/workspaces/sodashitsu/third_party/herdr/agent-detection/claude.toml:125) [Codexルール](/workspaces/sodashitsu/third_party/herdr/agent-detection/codex.toml:94)
- Claude Codeの実画面ではカーソルx=2、二本の罫線と空の「❯」、フッター「⏵⏵ auto mode on (shift+tab to cycle) · ← for agents」。Codexはx=2の「› Ask Codex to do anything」、モデル・作業先表示とショートカット行が見えた。現在のRust判定はいずれもUnknown。通常の観測は前面プロセス、現在画面と採取世代を別々に確かめる。 [判定](../../../crates/agent-observation/src/detect.rs) [画面](../../../crates/agent-observation/src/screen.rs) [現在の採用](../../../crates/server/src/runtime/panes/owner/observation.rs)
- 別の私用HOMEで、Codex自身のSessionStart、UserPromptSubmit、Stopの発火を両SDKの担当で観測した。Stopは同じセッションでstop_hook_active=false。CodexのStopは成功時にJSONを期待するため、検証コマンドの最後に空のオブジェクトを返した。通常環境のフック設定は現在の文書どおりCodexで信頼する。 [現在の導入](../../../docs/agent-reports.md) [Codexのフック](https://learn.chatgpt.com/docs/hooks)

検討順は、まず現行画面に既存の狭い表示判定を対応させる。待機権限の変更は別の工程で、同一会話の正規フックに基づく候補と、同一の実行・前面・空の入力欄を現在の端末で再照合する。画面の再照合は進行中の担当だけで行い、端末出力の世代で結果を再利用できるか確かめる。通常手入力や認可の喪失では既存の送信ガードでEnterを止める。Claudeは約60秒後の通知から15秒過ぎた時点、Codexは公式Stop後をそれぞれ実クライアントで検証する。

実WebSocketでCodexの同じ入力行を確認すると、本文欄の開始セルである列2からプレースホルダーがdim=true、文字「›」はbold=trueだった。本人が同じプレースホルダー文字列を通常のスタイルで入力しHomeで戻った場合と区別できる。通常画面観測を拡張する場合も、対象領域・カーソル・装飾・フッターの組合せで判断し、欠けた情報ではUnknownを返す。 [セルの装飾](../../../crates/terminal/src/view.rs)

実Claude Codeの現在行にはプロンプト記号の直後にU+00A0が一つある。公開テキストから採取した空白を除いた表示では見えなかったため、隔離試作の画面採取時に生の行を確認した。現在の画面は同期更新中ではなく、対象24行に折り返しもない。入力欄の1セルだけでこの非改行空白を認め、一般の行の正規化や空白除去には広げない。 [画面の原値](../../../crates/agent-observation/src/screen.rs)
