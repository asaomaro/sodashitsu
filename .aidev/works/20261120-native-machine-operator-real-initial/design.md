# 設計 · 両実エンジンに指示が届くことを確認する

## 初回指示

- AC1: Rust SDKとNode.js SDKそれぞれでClaude CodeとCodexを一度起動する。隔離したA/B、実OpenSSH、承認用WebSocket、既存のSDK例を再利用する。起動結果のペインとrun IDを、Aで実エンジンへexecする入口が環境から記録した `SODA_PANE_ID`、`SODA_PANE_RUN_ID`、PIDと照合する。入口はペイン専用HOMEとループバック上のペイン専用URLを用意し、Sodaの起動引数をそのまま渡す。 [既存の起動fixture](../../../scripts/smoke_machine_operator_project_exec_a.py) [調査](research.md)

ループバックHTTPはClaude CodeにMessages形式、CodexにResponses形式の最小SSE応答を返す。Claude Codeではmessages、Codexではinputの末尾から、roleがuserのメッセージを選び、文字列またはtextブロックを照合する。ペインごとに最初の指示で固定Bの本文とそのrun固有のMCP名が一度ずつ現れることを確認し、合否だけを記録する。初回指示を省いた負対照はこの照合で失敗する。

## Claude Codeへの追加指示

- AC2: TypeScript版は必要に応じてブラケット付きペーストを使い、本文の後に1秒置いてEnterを送る。Rustの追加指示では、有効なときだけ生成した案内を `ESC[200~` と `ESC[201~` で囲み、無効なときは案内のバイト列をそのまま使う。本文の直後に他の入力を挟まないよう、Enterの `CR` までを既存キューの一項目に持たせる。 [TypeScriptのキュー](/workspaces/sodashitsu/packages/server/src/terminal/TerminalHost.ts:252) [TypeScriptの入力形式](/workspaces/sodashitsu/packages/server/src/agent/agentInput.ts:10)

書き込みの各段階で、現行run、認可、期限、保持している待機の世代を確認する。期限までに1秒の間隔を確保できない場合は本文の前に止める。本文後に手入力や失効が起きればEnterを送らず部分送信にする。案内と任意のペースト境界、Enterまでの全バイトを書いたときだけ送信済みとする。未送信と部分送信はそれぞれ失敗と結果不明に反映する。1秒の間隔を含めるため、追加指示のPTY受付期限は最大2.25秒、受付後の結果待ちは最大3秒にする。元の待機・接続の期限に従う。 [現在の入力認可](../../../crates/server/src/runtime/panes/prompt_input.rs) [結果の確定](../../../crates/server/src/runtime/operator_requests/machine/followup.rs)

Claude Code自身が呼ぶ公式のSessionStartとidle_promptを同梱sodactlへ届ける。両SDKは別々のClaude Codeのrunに一件ずつ追加指示を送り、次のモデルリクエストに受付ID付きのファイル案内が一度現れることと、AのファイルがBの本文と一致することを照合する。確定後に同じBのファイルを再受付し、同じ指示IDと送信済みの結果を返すことを確認する。この再受付後、ループバックで2秒間、同じ案内を持つユーザーメッセージが増えないことを確かめる。従来の一括送信ではモデルが次の入力を観測しない負対照を確認する。

## 回帰と隔離

- AC3: 各runに専用HOMEとループバック応答を用意する。同梱MCPの自動登録・起動は既存実OpenSSH試験、通常入力が実PTYに届くことはWebSocket入力試験、手入力で待機が失効することは実報告試験で再確認する。順次追加指示の実PTY試験で、最初はペースト無効、次は端末側のモード切替確認後に有効な案内バイトを照合する。 [同梱MCPの試験](../../../scripts/smoke_machine_operator_engine_mcp.py) [通常入力](../../../crates/server/tests/terminal_stream.rs) [待機の失効](../../../crates/server/src/runtime/panes/tests/agent_reports.rs) [順次追加指示](../../../crates/server/src/runtime/machines/scope/tests/machine_launch.rs)
