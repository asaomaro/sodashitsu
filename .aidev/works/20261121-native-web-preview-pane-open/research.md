# 調査 · ペイン内CLIのWebプレビュー起動

## R1 · 固定版の操作と受理

基準は `/workspaces/sodashitsu-main-live-assistant-agents` の `176b20258b2082fa92b70abebc07e08e3023caef`。

- `packages/cli/src/commands/preview.ts::runPreview` と `choose`。実ペインから候補一覧を読み、完全IDまたは4文字以上の先頭部分で一件を選ぶ。省略は一件だけの場合。明示した表示先も一件を選ぶ。元の起動要求は30秒の枠で一回送る。候補取得の代替経路は一覧だけを実行する。
- `packages/server/src/composeServer.ts` の `paneOps.register`。認証済みのソケットの自ペインを対象とし、接続のabortを依頼の回収へ結び付ける。
- `packages/server/src/preview/PreviewService.ts::open`、`ack`、`clientGone`。候補の状態・世代、現在の表示元と担当ヘルパー、除外ポート、16件・25秒を適用する。受理後にだけ `view_opened` を返す。元接続の終了は未受理依頼を回収する。
- `packages/web/src/components/WebPreview.vue::poll`。表示が有効な間は起動情報の候補・Origin・ブートストラップパス・期限を照合する。選ばれていない場合は表示の受理を延期する。固定版のACKは画面への引渡しであり、Rust版の配布Vueは前作業で現在のナビゲーションUUIDと書出しまで検証する。 [Rust版の実試験](../20261121-native-web-preview-vue/test-result.md)
- 同じ `WebPreview.vue` の `poll`、`closeDisplay` とテンプレートは、受理済みiframeを依頼IDごとに保持し、新しい表示を選ぶ。表示の選択は `v-show` を使い、閉じる操作は選択中のIDだけを送る。Rust側の依頼一覧とヘルパーは、同じ表示先で複数の依頼IDと個別の起動情報を既に扱える。

## R2 · Rustの変更の起点

- `crates/sodactl/src/web_preview.rs::linux::run` の候補操作は `pane_invocation::linux::{scope,call_preview}` を使う。`scope` は既存のペイン実行の環境を使い、`call_preview` はUID、期限、返信の同一pane/runを検査する。候補の `list` と現在の `viewers` は実装済み。CLI側の通常操作の上限は3秒。
- `crates/protocol/src/pane_invocation.rs::Request::{parse,encode}` と `crates/protocol/src/web_preview.rs::{encode_pane_reply,parse_pane_reply}` は閉じたメッセージと最大サイズを持つ。管理WSにはWeb側の `preview_prepare` があり、実行資格の異なるペインソケットと入口を分けている。
- `crates/server/src/runtime/pane_invocation.rs::connection` はUIDで審査し、最初の要求を2秒・16接続に制限する。`pane_invocation::preview::serve` はHubに短いジョブを渡し、同じrunゲートを物理的な `try_write` で確認する。`pane_invocation::question::serve` は長い待ちに専用枠を使い、初期枠を返し、入力側のEOFで待機を打ち切る。
- `crates/server/src/runtime/panes/hub.rs::preview_invocation` は現行runとペインcapability、作業先を確認する。短い操作は `Clients::while_running` と `BindingRun::lock_current` を既に取る。`BindingScope::publish_preview_group` も同じrunのロックを取るため、その入口から長い依頼予約を二重にロックできない。 `crates/server/src/runtime/panes/work_binding.rs::publish_preview_grants`
- `crates/server/src/runtime/panes/preview.rs::Registry::apply_preparation` が候補世代・ポート・表示先・ヘルパーを選ぶ。`crates/server/src/runtime/panes/preview/preparations.rs::{Owners,Proof,ActiveEntry}`、`preparations/offers_state.rs::Registry::offer`、`preparations/transfer.rs::TransferProof` が仕事の取得、起動情報、受理と実転送で同じ依頼を検証する。
- `crates/server/src/runtime/lifecycle.rs::RunSendGate` に失効、非ブロッキング書出しを囲うロック、終了待ちが揃う。`crates/server/src/runtime/panes/preview/preparations/offers_state.rs::Offer` は受理済みのwatchを持つが、準備直後の依頼には受理の待機者がいない。配布Vue側の起動情報の取得と受理は `web/src/components/PreviewViewer.vue::{findOffer,mountOffer,appLoaded}`。

## 設計への申し送り

同じ依頼表にペインソケットの元接続を追加すると、現行の表示元・ヘルパー・物理SSHへの照合を使える。既存の短時間枠で受理まで待つと他の操作が詰まるため、長い待ちには独立した枠が必要。UIを選び直さない限り未選択の依頼は期限で終わるという現行の受理条件を維持する。受理の通知は元ペインソケットにだけ返し、受理後の表示の寿命は現行の表示元と担当ヘルパーに任せる。
