# 次の調査 · Codexの公式Stopから同じ会話へ指示する

- Rust版の現行 `crates/sodactl/src/agent_hook.rs` はCodexのSessionStartとUserPromptSubmitを受けるが、Stopは未対応。公式のStop自体はモデル処理の終了イベントで、入力欄を操作できる状態は現行端末の観測で確かめる必要がある。 [Codexフック](https://learn.chatgpt.com/docs/hooks#stop)
- 隔離した実Codex 0.166.0で、Rust SDKとNode SDKのrunがいずれも同じ会話についてSessionStart、UserPromptSubmit、Stopを配信した。最初のStopは `stop_hook_active=false`。出力の `{}` はCodexのコマンドフックの応答に限る。prodの既存の無出力 `sodactl` は維持し、Codexのユーザー設定のコマンドで空オブジェクトを出す候補。検証 `/tmp/soda-native-machine-operator-inspect-codex-hooks.log`。
- 直接使える15秒枠は既存のClaude Code用に留める。Codex Stopは公式イベントとして現行run・会話に保持した候補からだけ、通常操作元の有界な物理観測と同じ前面・実入力欄を照合する経路を使う候補。Stopの再実行、別会話、手入力と停止、入力欄が未表示のケースを拒否する。
- Stopの本文を送信・保存する必要はない。現在のJSONの入力上限は通常32 KiB、Claude SubagentStopが128 KiB。CodexのStopの本文を含む実フレームの上限を確認し、大きなフレームを許す場合はそのエンジンとイベントに限定する。
- OpenSSHの実試験で、隔離された現行Codexの初回応答後、RustとNodeの各SDKで追加指示を送り、固定Bの元の本文、Aの保存、同じ指示IDとモデルで観測した最新ユーザー入力を照合する。公式フックの信頼は通常の案内を使い、隔離検証の設定は専用HOMEへ置く。

## 実クライアントとTypeScriptの再確認

- 公式説明はStopに `turn_id`・`stop_hook_active`・`last_assistant_message` が付き、終了0にはJSON応答を要求する。両SDKで起動したCodex 0.166.0では最初のユーザー送信とStopのturn IDが同じ36文字だった。未対応版では各起動の公式Stopから2秒経って登録した指示がいずれもqueuedとなり、12秒の観測窓で入力がなかった。`turn-baseline.log` に採取した。 [公式Stop](https://learn.chatgpt.com/docs/hooks#stop)
- TypeScript版の `packages/server/src/agent/AgentIntegrationInstaller.ts` と登録の試験ではCodexの導入対象はSessionStartで、公式Stop専用の既存実装は見つからなかった。固定BからのPTY受付は引き続き先に移植したペーストとEnter、同じ会話、認可、物理入力順序の経路を使う。
- 隔離試作では公式Stopを現在のturnに結びつけ、Aの通常起動完了から対象runの登録を有効にした。CodexのCPU割当だけを最大4にした試験ではRustとNode.js両SDKが追加指示を一件ずつ実モデルへ届けた。製品の受入では通常のCPU割当で実行し、観測上限については先に同じホストで再確認する。

通常のCPU割当の再試行では、初回応答付近の所有ツリーで64スレッドと63スレッドを数えた。現在の64スレッド上限のまま、両SDKで正式通知から追加指示が実モデル入力へ届いた。上限だけを256にした試作も成功した。現在のスコープで上限を増やす根拠にならないため、製品は共通の64スレッド・二枠・期限を使う。`prototype-default-cpu-64-live.log` と `prototype-default-cpu-live.log` に採取した。 [現在の上限](../../../crates/pty/src/linux/observation/proc.rs)
