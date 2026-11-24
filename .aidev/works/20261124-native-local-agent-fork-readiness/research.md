# 調査 · 分岐先の起動状況

## 固定TypeScriptの処理

- 固定 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/agent/AgentForkRunner.ts` の `forkLocked` は、子への起動入力を終えてから結果を返し、`continueInBackground` で子の検知を続ける。実行に成功したと通知する段階と子の入力待ちを確認する段階は別。
- 同ファイルの `DEFAULT_TIMING` は、通常の検知期限、知らせを送らない同じ場所では最大2分、見かけのidleから再確認まで800ms。`agentWait.ts` の `detectedAgent` と `handsFree` は期待した種類と同一のinstanceを照合する。blockedでは終了せず、エージェントの消失や別の種類は失敗にする。TypeScriptは待機期限とreadyを別の段階で記録できる。
- `packages/cli/src/commands/agentFork.ts` は既定で進行結果を待ち、`--no-wait` ではPTYへの送信の応答で返す。Vueの `AgentForkDialog.vue` は閉じた後も進行を続ける。後続の利用面を同じRustの状態へ接続するとこの差を保てる。

## 現在のRustの部品

- `crates/server/src/runtime/ws/agent_fork.rs` は通常管理資格、操作ID、子runと `Launch::Launched` を確定する。子を生成しただけの状態、送信不明や取消では子の検知成功を名乗らない。
- `runtime/agents/binding.rs` の `Context::bind` と `admit` は通常の呼び出しを現在のworkspace・pane・runに結ぶ。`panes::Hub::observe_agent` は既存の実PTYの観測を使う。観測は `agents::RUN_INTERVAL` と `Resources::reserve` の枠を共有し、`agent-observation/src/model.rs` に種類、インスタンスUUID、idle/working/blocked/unknown、鮮度がある。子に通常入力を送る必要はない。
- 正常に開始した通常管理資格の `CallerGrant` は接続そのものと別の現在性を持つ。同じ認証で画面を開き直せる。観測側の資格が失効した場合は内部観測を打ち切る。結果を返す管理接続でも資格を改めて確かめる。
- `agent_keys.rs` と `approval_reply.rs` は既存の観測枠を利用し、Busyの間に上限のある再試行を行う。分岐の確認ではこれを送信処理と独立に使える。forkの全runを無期限に監視する必要はない。

## 設計で決める点

起動の送信確定から、同じ子と起動操作にだけ紐づく有界な確認結果を作る。確認が閉じられたときも、別接続に伝える値と旧runへの妥当性確認を決める。確認結果にPTYの生出力や会話IDを含める必要はない。
