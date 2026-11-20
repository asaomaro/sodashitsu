# タスク · 実エンジンへの初回と追加指示

- [x] T1: PTYの追跡入力に、間隔を置く二つの書き込みを追加する。
  対象: crates/pty/src/linux/{mod,io,owned}.rs と未対応OSの同じAPI。
  依存: なし
  AC: AC2, AC3
  点検: 入力キュー、期限、失効、部分書き込みを独立点検する。
  検証: 追跡入力の本文後、Enter待機中の通常入力を実PTYに予約する。子が受け取る本文、Enter、通常入力の順と全バイトの受領値を照合する。本文後に許可を外した場合は本文だけと部分送信、開始前から間隔の余裕がない場合は0バイトと未送信を確認する。既存の入力長、枠、期間、停止を回帰検証する。
- [x] T2: 追加指示で現行端末モードを使い、本文とEnterを別送する。
  対象: crates/ptyの入力ガード、crates/server/src/runtime/panes/{owner,prompt_input,hub}.rs、operator_requests/machine/followup.rs、crates/server/src/runtime/machines/scope/tests/machine_launch.rs、docs/operator-requests.md。
  依存: T1
  AC: AC2, AC3
  点検: 現行run、許可、待機世代、手入力による失効、報告期限を独立点検する。
  検証: 同じ実PTYの二つの連続指示でモード無効時の通常本文と、有効時に案内だけを囲んだ本文を照合する。Enterは本文の1秒後に送る。次の待機報告から案内の本文を送り、その後の間隔中に現行のペインへ手入力する。手入力は実PTYに届き、古い待機のEnterは送られず、保存した同じ指示IDは結果不明になる。短い期限では本文を送らない。これまでの両SDKによるPTY試験を再実行する。
- [x] T3: 実クライアントのモデル入力を起動確認で観測する。
  対象: scripts/smoke_machine_operator_real_input.py、scripts/smoke。固定PJの実SSH・SDKの治具を再利用する。
  依存: T2
  AC: AC1, AC2, AC3
  点検: 配布用差分の独立レビュー。
  検証: Rust・Node.js両SDKとClaude Code・Codexの4組で各1回起動し、最初のユーザーメッセージ、固定Bの本文、別々のMCP登録を照合する。Claude Codeの公式待機フックの後、各SDKが起動したrunの次のターンに指示ID付き案内が一回届き、Aの保存本文がBの原文と一致し、Bが同じIDでsentを返す。同じ指示ファイルの再受付で同じIDとsentが返り、モデル入力が増えない。初回指示を省いた負対照と、追加指示を旧一括書式で送った負対照がそれぞれ失敗する。実MCPの登録と起動、WebSocketの通常手入力、手入力による待機失効の既存試験も再確認する。実エンジンには私用HOME、ループバックのモデルと隔離作業先を使う。
