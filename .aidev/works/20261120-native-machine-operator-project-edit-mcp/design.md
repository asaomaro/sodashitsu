# 設計 — 担当MCPの版付き編集

## 型と中継（AC1・AC2）

MCPのルートは単一objectで operation=edit の read/save/status を公開する。read は path、save は path・document_id・version・text、status は path・document_id だけを受理する。相対位置と最大パスは pane_edit::path、現行UUID・SHA-256・UTF-8 は同じ FilePath、Id、Version、Text で検証する。sodactl project_read の Query::Edit を作り、既存Unixの照合済みヘッダー、短い交換と固定B回線、送信不明の分類および同じ応答パーサーを使う。成功のテキスト結果はCLIと同じ本文・票・版または状態・効果。拒否・通信の失敗は ProjectEditError と既存の診断、不正引数は invalid_arguments とし、元IDを保つ。

基礎の運用は、同じ担当とpathへの票、保存前に元ファイルの版を照合、確定した同じ票の状態を維持する。MCPのEOF、JSON-RPC通知および応答喪失を保存の再送や取消しに使わない。Aの応答を失っても、現在の認可と接続が保たれている間は同じ票を照会できる。認可または回線が失効すると旧ペインの照会も拒否し、Bが確定した変更は独立したBの観測で確認する。

## 公開時の認可（AC2）

Aの保持ログイン・物理回線・runを、読み取り・照会・保存結果の実ソケット書き込みごとに確認する。内容を出す前に資格を失った読取り・照会はファイルとGitと同じ stale_pane とする。保存の変更がすでにBへ届いた可能性がある場合、保存結果の公開を抑止した時は outcome_unknown。認可が保持されている間に返す開始前の失敗・受付済みの状態や既存の保存効果は変えない。部分応答ではEOFで閉じ、MCPは元IDの型付き失敗を返す。

## 予算（AC3）

512 KiBの本文がJSONの6倍に膨らむ場合も、既存の編集の最大フレームとMCP封筒を収容する。全体の入力バッファ上限を workspace-files::limits::LARGE_BYTES + 16 KiB とし、128 KiBを越えるのは相関可能な edit/save の tools/call だけにする。ペインの編集フレームは従来の LARGE_BYTES（3 MiB + 16 KiB、別枠で末尾LF）を使う。MCP出力は内側JSONを引用した結果と封筒を含めて6 MiB + 64 KiB。上限の本文で実際に両方のフレームを往復する。入力の深さ・ノード・本文・UTF-8・応答整合の検査を維持し、通常のデータでは必要量に応じたバッファを使う。

## 実行検証（AC4）

実OpenSSHで同じパスをAとBに置き、両SDKの4ペインから最大本文を編集。CLIの編集用読み取り・状態照会との一致、版違いで保存しないこと、管理用パスや別の担当を拒否することを確認する。個別の応答だけを失った保存は、固定Bへの一回の効果をディスクで観測し、同じ票の状態を現在の認可で照会する。PTYまたは回線の終了時は別の対象へ移らず、古い操作を開始しない。公開の前に認可を失う実ソケットで、読み取り応答と保存効果の区別を確認する。既存のfile・Git・exec、通知と上限も再検証する。

## 依拠する既存の事実

- 保存前の版と編集票、状態と効果の検査は既存のペイン編集型とCLIにある。 [ペイン編集型](../../../crates/workspace-files/src/pane_edit.rs) [CLI](../../../crates/sodactl/src/project_read.rs)
- Bへの転送は保持ログイン、接続、runを同じAccessから受け取る。実ソケット公開用のガードもここにある。 [アクセス](../../../crates/server/src/runtime/operator_requests/project_read.rs)
- MCPは単一オブジェクトの入力を両エンジンで確認済み。現在のNDJSONリーダーは要求長に応じてバッファを増やす。 [エンジン試験](../20261120-native-machine-operator-engine-mcp/test-result.md) [フレーム処理](../../../crates/extension-host/src/lines.rs)

## 受け入れ基準との対応

- AC1: 利用者のreadに渡すパスから票と版を取得する。返った票と版を保存に渡し、同じ票で状態を照会する。saveのtextは利用者から受け取り、空を含む既存のUTF-8型で検査する。
- AC2: 現在のペイン資格で取得した固定AccessをBへの転送とAの実公開に使う。ゼロバイトの失効は読取り・照会ではstale_pane、受付済みか不明な保存ではoutcome_unknown。部分応答の失効は追記なしで閉じる。MCPの元IDのエラーは保存の既存送信後診断または読み取り・照会の診断を使い、Bのデータを含まない。
- AC3: 128 KiB超は認識済みのJSON-RPC IDがあるremote_workのedit/saveだけ処理対象にする。保存本文512 KiBを再読取りし、1バイト超過では本文が変わらないことを確認する。通知に副作用は発生しない。
- AC4: Rust・Node.js SDK両方の4実PTYで、Aの作業ルートと呼出元cwdに異なる同名ファイル、Bの固定先に編集対象を置く。実CLI保存の開始を保留し、共有枠を占めた状態の実MCPにbusyが返ることを確かめ、Bの受付後の応答喪失と認可失効時の0バイト・部分公開を別々の治具で再現する。保存一回は、既存のB側受付・効果と同じ編集票の照会または独立したBの観測で確認する。
