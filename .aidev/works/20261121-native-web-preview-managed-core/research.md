# 調査 · 手動・自動で共有するRustプレビューヘルパー

## R1 · 固定TypeScript版

固定版は `/workspaces/sodashitsu-main-live-assistant-agents` の `176b20258b2082fa92b70abebc07e08e3023caef`。

- `packages/server/src/preview/ManagedPreviewHelpers.ts::start` と `packages/cli/src/commands/preview.ts::helper` は、同じ `LoopbackGateway.listen`、`rpcPreviewTransport` と、依頼IDごとのgateway保持・閉鎖を使う。管理側とCLIの違いは、対象を開く接続の取り方、停止と起動完了の返し方。どちらもループバック転送用のプロセスやPTYを新たに起動しない。
- `packages/server/src/composeServer.ts:815–834` はlocal端末では内部の認証済み操作を呼び、remote端末では選択済みmachineの現行リンクからRPCを開く。接続が終わった場合は管理側に知らせる。browserから同じPCを確かめる証明は `LocalPreviewProbe.ts` と `packages/web/src/preview/helperProbe.ts`。証明と操作元サーバーの運用は後続に分ける。
- 固定版の制御が一回の `preview.work` で仕事とactiveを得るのに対し、現行Rustでは `preview_helper_work` と `preview_helper_active` が個別。Rustで受入済みの認可と現在のiframe読み取りを維持し、固定版と同じ目的のために二系統の転送実装を作らない。

## R2 · 現行Rustの信号と制限

- `crates/sodactl/src/web_preview/helper.rs::{perform,drive}` は保存された管理ログインまたはCLIからのセッションと、現在の機器scopeを使って管理WSを開く。実行終了からの停止はsignal、起動を示すJSONは標準出力。 `drive` が実際の割当てを厳密に読み、指定表示とOriginを検証し、準備済みを通知する。
- `helper/session.rs::maintain` はRPCの所有タスクと呼出し元の停止を一つの寿命にする。登録リスナーとアプリは同じ表示・依頼IDに属し、`Action::Active` が不在のIDだけのgatewayを回収する。11秒以内にactiveを確認すること、接続終了で保持全件の回収、読み取りの観測は現行の単体試験と物理試験にある。
- `web_preview/gateway/{access,navigation,transport}.rs` は、固定ループバックHost、親Originと認可Cookie、ナビゲーションの証明、上流ヘッダーの検証、HTTP・SSE・WSの上限を持つ。分割した処理をRust共有ライブラリへ移し、判定を増やさず使える。
- `gateway/transport/actor.rs::drive` のWS固有の呼出しは、`Socket::call_with_start` の一箇所。未送信の `Ok(None)`、送信以後の異常、形式拒否、サーバーの確定コードを区別する。一般制御と転送データを別枠に入れ、確定した容量拒否のときだけ条件付きで待ち直す。
- `crates/sodactl/src/ws_client.rs` は `reqwest::RequestBuilder` で既存HTTPからのupgradeを得る部分と、tungsteniteによる操作・返信照合の部分で構成される。後者に必要なのは非ブロッキングの読み書き、時間、プロトコル定義だけ。現在のVPN/HTTPS、Soda session、機器の選択は分離済み。試験 `ws_client::tests::pair` が実TCPでWSを起動し、CLI本体とgatewayの制御試験がそれを共有している。固定の物理送信境界を保つには共通のフレーム処理も再利用する。
- [既存の実起動](../20261121-native-web-preview-gateway/test-result.md) は隔離したA・B、実Chrome、実OpenSSH、同じヘルパーのB2とAのPTYで、データ・終了と現在の接続を観測している。 `scripts/smoke_web_preview_gateway.py` をそのまま使える。

## R3 · 分離の判断

手動のCLI入口はCLI特有のHTTP接続、セッション、引数、OS signal、標準出力を維持する。現在のWS要求と返信の照合、および同じgateway/Sessionを、呼び出す側の認証や出力に依存しないRustの入口から使えるようにする。次の作業のlocal管理接続は現在もAの所有が証明できる操作だけを中継し、remoteの入口は既存の機器用WSの範囲内にする予定。今回の受入では、新規管理ルートやUIより前に、同じRust処理を代替接続でも直接呼べることを実際のリスナーと上流から確かめる。
