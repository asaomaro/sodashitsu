# 調査 · 実エンジンの初回指示と追加入力

2026-11-20 JST、Codex CLI 0.166.0 と Claude Code 2.1.319。作業用HOME、制限した環境、ループバックだけのモデル応答を使った。実アカウント、元の操舵室、既存会話は使用していない。

- `InitialLaunch::machine_instruction` は接続先Bで固定した64 KiB以内の指示を、一件の起動時引数にまとめる。操作元Aの実PTYで、実行世代ごとのMCP名と `remote_work` を案内する。実行場所はAにある作業ディレクトリ。 [起動処理](../../../crates/tasks/src/file.rs) [MCPの受入](../20261120-native-machine-operator-engine-mcp/test-result.md)
- 既存の実OpenSSH試験はRustとNode.jsの両SDKが作った依頼を起動する。端末役の治具が受けた引数と、別の実エンジンのMCP登録確認は、それぞれ検証済み。初回指示をモデルが受け取ったことは、正式な配布用構成の試験で確認する。
- 両実エンジンを単体の実PTYで起動し、最初の指示と、応答後85秒に端末から送った別の指示が同じローカルサーバーに到達した。Claude Codeは `SessionStart → UserPromptSubmit → Stop → Notification → UserPromptSubmit` を出した。これは端末に直接入力した試行であり、拡張からの受付やAの送信許可の検証は別に行う。
- A/B試行は、Aが作る実PTYの実行ファイルのPATHだけを治具で設定し、実クライアントへexecする。起動引数・run・paneはSodashitsuが設定する。モデル用サーバーはループバック上の各ペイン専用パスで出所を区別し、実プロンプトを保存せず、合否に使うマーカーだけを保持する。
- Claude Codeでは本体の待機材料が公式 `idle_prompt` の一通知で、権限に使える窓は15秒。単体の85秒試験では端末から入力できたが、その事実だけで窓が終わった後の自動入力を許可しない。Codexの既存フックは同じ会話の始動/終了・手動入力による取り消しまでを扱う。

## 再現した不具合

隔離した実A/BにClaude Codeの公式フックを実sodactlへ登録した。旧版では、RustとNode.js SDKの追加指示はBへsentと報告された。実プロセスのフックはSessionStart、UserPromptSubmit、Notificationを記録した。追加分に対応する次のUserPromptSubmitとループバックのモデルリクエストは待機期限内に観測できなかった。初回指示は両SDKの起動で観測できた。

同じ実クライアントに対する単独のPTY試験では、生成した指示ファイル名の案内とCRを一回の通常書込みにまとめると次のターンは発生しなかった。案内をブラケット付きペーストで囲んでCRをその後ろに置くと、一回の書込みで次のターンがモデルへ送られた。本文を書いた後に時間を空けてCRを送る方式でも届いた。TypeScript版と同じ、モードに合わせた本文と1秒後のEnterを用いた隔離試作では、両SDKが起動したClaude Codeで最初の指示と追加指示を、両SDKが起動したCodexで最初の指示を観測した。正式な受入では、配布用バイナリで同じ結果を得ることと、失効時に残りのバイトが送られないことを確認する。

## TypeScript版の実入力

接続先からの追加指示は `WorkAgentLauncher` の入力コールバックから `composeServer.ts` を経て `agent.prompt` に入る。担当の待機状態を再確認してから `TerminalHost.writeModal` に進む。端末ミラーをflushし、現在のペーストモードに合わせた本文とEnterを別の入力にして、間隔を1秒置く。その間の他の端末入力は同じキューで順序を保つ。実際に二つの書き込みに分かれることは既存の端末テストで固定されている。 [接続先からの入力](/workspaces/sodashitsu/packages/server/src/composeServer.ts:770) [入力の組み立て](/workspaces/sodashitsu/packages/server/src/surface/methods/agent.ts:93) [端末キュー](/workspaces/sodashitsu/packages/server/src/terminal/TerminalHost.ts:252) [回帰テスト](/workspaces/sodashitsu/packages/server/src/surface/methods/agent.test.ts:100)

Rustで確実に引き継ぐ動作は、モードに応じた本文、Enterの別送、他の入力を間に入れない順序、書き込み前の対象照合。Rust側は既存の追跡入力の期限・失効・部分書き込みを維持する。現行の750 ms予算と1秒の入力間隔は両立しないため、追加指示の局所的な受付期限だけを見直す。
# 実装アンカー

- Node版の送信入口は composeServer.ts の workAgentLauncher コールバック、surface/methods/agent.ts の agent.prompt、agent/agentInput.ts の pastePayload、terminal/TerminalHost.ts の writeModal / runModal。受け入れの既存テストは surface/methods/agent.test.ts:100 と TerminalHost.test.ts:72。
- Rustのファイル名から生成する案内は operator_requests/machine/prompt_file.rs::PromptEntry::input。Bからの本文は含まないので、ペーストの終端記号を取り除く一般機能の移植は不要。待機の世代と通常入力は panes/prompt_input.rs。最新の端末モードは panes/owner.rs の run が所有する LiveSession::view で得られる。
- サーバが確認した後は pty/src/linux/io.rs の既存の追跡入力パケットに本文とEnterを一体で所持させる。本文を送ってから時計を開始する。期限を超えず両方を送れる余裕を受付で確認し、本文の後で認可を失えばEnterを送らない。パケットを処理する間は既存ライターのキューで他の書き込みを後ろに置く。通常入力による現行の失効は保持する。
- 受領を待つ operator_requests/machine/followup.rs の現行1秒タイムアウトと、panes/prompt_input.rs の750ms上限を、1秒の間隔が入っても余裕がある上限へそろえる。書き込みの結果は全量/部分/未送信で区別し、送信状態を返す。
- TypeScriptと同じ現在のペーストモード判定と1秒別送を、隔離した実Claude CodeとCodexへ直接送った短いPTY試行では、両クライアントが次のモデルリクエストを送った。送信後の機能試験も同じ境界を使う。
