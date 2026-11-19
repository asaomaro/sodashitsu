# 設計 — 操作元からの承認と専用担当の起動

## 依拠する既存の事実

- 現在のAの接続とWebSocketは `runtime/machines/{scope,proxy/operator}.rs` で別々に照合する。引受の結果には対象UUIDに相関した `Summary` と最初の指示を持つ。
- `runtime/panes/operator_jobs.rs::execute` は現在のHubとPTYを使って、保存を先に済ませ、確定・実行・現在runへの公開を順に行う。状態を不明にした場合も既知の子を回収し、同じ承認で新しい実行を予約しない。
- `crates/tasks/src/file.rs::InitialLaunch` は作業先をFDで保持し、実際の子の起動前に名前とFDの一致を再照合できる。利用するエンジンはClaude CodeとCodexの2つ。

## 利用者の指定

Aの通常セッションと実WebSocket、Aで選んだscopeと物理接続、Bのworkspace、依頼ID、一回分のoperation UUIDを指定する。承認された依頼の結果は同じセッションとWebSocketだけが操作IDで照会できる。Aの利用者は対象を一覧で確認して明示的に操作する。このAPIでは、実行体・引数・Aのcwd・Bのパスの指定を受け付けない。

## 受付、引受、起動

1. Aで受付の所有・上限・現在の接続を確かめ、同じ操作IDと同じ内容なら既知の状態を取得する。一つのBの依頼に対する同時操作が同じ確定を繰り返さないようにする。
2. Aの同じ現行画面からBの引受を一度だけ要求する。型が一致するBの応答で、固定した初期本文と引受値を取得する。送信後の結果不明は終端の不明として保持し、接続を張り直して自動再送しない。
3. Aは自分の状態領域に専用の私用作業先を用意し、固定のエンジンとPTY、最初の指示を用意する。既存のHubが保証する通常の保存、起動の確定、実runの公開を使う。指示と引受値は通常状態に保存しない。保存済みペインの通常再起動は当初の指示を再実行しない。
4. 確定前にBの引受を照合し、Aの画面・接続・期限とAの作業先を再確認する。未確定の停止や失効では起動しない。子の実行後に応答が失われた場合は結果不明として扱い、子の所有は保つ。
5. Aの現在の結果には操作ID、状態、既知の場合だけAのworkspace・tab・pane・runを含める。Bへの作業用ツール、担当の状態報告と追加指示は後続で結線する。

## 検証

現在のAとBの隔離fixtureで、実SDKの指示をA直近の固定CLIへ渡し、実PTYで現在のrunを観測する。競合、別セッション、切断とプロジェクト変更、実行体がない場合、再起動を区別する。保存状態に指示と引受値がないこと、元の依頼を再送しないことを調べる。

## APIの値と上限

入口は通常の `POST /api/v1/work/machine-operator-launch`。本文と応答は各4 KiB。 `action: "launch"` は `operation_id`、`scope_id`、`connection_id`、`workspace_id`、`request_id` を必須とする。 `action: "status"` は `operation_id` だけを持つ。IDは完全UUID。WebSocketは共通の `Soda-Connection-Id` に指定する。

結果は `operation_id`、依頼の `request_id`、`state` を持つ。状態は `accepted`、`starting`、`launched`、`failed`、`unknown`。Aの実行先が確定した結果に限って `location` にworkspace、tab、pane、runのIDを返す。 `failed` は値を限定した `failure` を持つ。本文や引受値は結果に含めない。

起動中は2件、台帳は終端の結果を含め全体100件まで。受付したジョブに30秒の期限を設け、完了結果は10分保有する。同じ依頼の競合は、Bのサーバー個体・workspace・依頼の組で扱う。Bの引受が消費されている操作は、新しいAの操作IDで実行を繰り返さない。

## 受け入れ対応

- AC1 通常の資格、Aの操作ID、Bの選択と状態の観測。
- AC2 Bの受理済み本文、Aの固定CLIと私用作業先、通常保存。
- AC3 最終照合、停止、送信結果の不明と重複抑止。
- AC4 実A/B・実PTY・配布の正常系と失効、通常復元。
