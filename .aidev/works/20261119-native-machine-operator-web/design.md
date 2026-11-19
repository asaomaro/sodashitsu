# 設計 — Vueから接続先の担当依頼を承認する

## 接続と対象

`App.vue` が遠隔ワークスペースを開くときに作る既存の `monitor` は、操作元への通常WebSocketを持つ。Vueの遠隔ワークスペース自身はBのWebSocketを使う。両APIは `monitor` のルートHTTPと同じ画面の接続IDを使う。 `MachineTransport` の既存の中継URL許可リストには追加しない。

表示と承認は `scope_id`、現在の `transport.connection`、表示中の `workspace_id`、Aの画面世代で固定する。機能の広告、遠隔の現在性、操作元と遠隔の両方が利用可能な状態を確認する。接続先の変更・復旧・画面切断で、実行可能な行と進行中の応答の適用を破棄する。既存の `controlsBlocked` に従い、他のモーダルと重ねない。

## 一覧、承認、結果

一覧は上限内で厳密に読み、行をワークスペースに相関させる。次のページは利用者が押したときだけ取得する。作業ファイルはテキストとして表示する。明示的に「このPCで起動」を操作すると operation UUID を一つ固定し、申請を一回送る。承認中の同じ行を再操作できない。同じ画面で保持する状態は有限、未確定の操作は上書きしない。

`accepted` または `starting` は、30秒のサーバー期限と短い猶予内で `status` のみを読み取る。送信応答が不明のときも同じUUIDの `status` を確認し、承認は再送しない。受付したか不明な操作の照会が404になった場合は読み取りだけを続け、期限までに観測できなければ不明を表示する。利用者が画面を離れたときはタイマーと待機を取り消す。別画面で古い操作IDを引き継がない。

完了した行に「このPCのペインを開く」を表示する。Aのworkspace/paneを既存の切替確認へ渡し、未保存の文書や進行中の操作の保護を通す。Aに戻った直後の通常画面が `ready` になったら一度だけ当該ペインを選ぶ。ペインが現行の状態になければエラーを表示する。

## HTTPの契約

- 一覧はAの `POST /api/v1/work/machine-extension-operator-requests`。本文は `scope_id`、現在の `connection_id`、`workspace_id` と任意の `after_request_id`。応答上限64 KiBで4件まで。各依頼は昇順で、カーソルがあれば最後の依頼IDに一致する。依頼の対象 `workspace_id` も照合する。
- 承認と照会はAの `POST /api/v1/work/machine-operator-launch`。`launch` は同じ接続先の3つのIDと `request_id`、新しく生成した `operation_id`。照会の `status` は `operation_id`。 `Soda-Connection-Id` にAの通常画面を渡す。HTTP 202の受付と200の照会を区別し、応答は4 KiB。照会も承認結果の `operation_id` と `request_id` を照合する。
- `pending` の行だけを起動できる。承認の `launched` には実行先、`failed` には既知の理由、`accepted`、`starting`、`unknown` には基本の欄だけを許可する。

## 検証

`web/tests/machine-workspace.spec.ts` が使用する実A/B OpenSSHの起動環境を利用し、UI用の専用fixtureに拡張の依頼と固定CLIを準備する。アプリへ入力したボタン、一覧、結果、Aへの表示切替はDOMとブラウザの要求から確認する。文字列やAPIをスタブで返す試験は、応答喪失や物理接続の差し替えの条件を制御するときに限定する。

- AC1 一覧の相関、空とページ、更新の表示。
- AC2 Aの画面と選択の固定、操作者による一回の承認、通信喪失。
- AC3 同じA画面で照会し、既存の確認を経由して実行先を開く。
- AC4 配布アセットと実Chromium、実A/B、OpenSSHの隔離環境。
