# 調査 · 開発Webアプリの表示先を許可する

## 調査の問い

固定版は表示先の権限をどこに持ち、どの操作で作成、更新、廃棄するか。Rust版で同じ寿命と実行先を管理できる既存の入口はどこか。

## 判明した事実

- 固定TypeScript版 `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/preview/PreviewService.ts::watch/unwatch/viewerList` は認証済みdesktop/mobileのclient IDとview IDを使う。同じ組・pane・originの再登録は90秒の更新、別paneや別originなら前を廃棄し別ID。最大32件で、client終了とpaneの消滅、期限で廃棄する。 `poll` が期限を更新する。
- 同版 `packages/protocol/src/preview.ts::PreviewOrigin` は512バイトまでの正規originでHTTPSまたはループバックHTTP。viewer IDとview IDはUUID。 `packages/server/src/surface/methods/preview.ts` で通常画面とペインから使う操作が分かれる。 `packages/cli/src/commands/preview.ts` の `viewers` は表示先の候補を確認する。
- `packages/web/src/components/WebPreview.vue` で paneと画面の選択、許可、解除、パネル終了、機器選択と接続の切替を処理する。Vueのパネルを開いた状態で接続・対象変更の監視から許可をやり直す経路がある。今回の画面は現在runへの明示許可を持つので、接続・run変更は以前の許可を破棄し、次の画面操作で作り直す。
- Rustの `crates/server/src/runtime/http.rs::valid_origin/websocket` は通常のUpgrade時点で管理hostと渡されたOriginを照合する。 `runtime/machines/proxy/websocket.rs` はAの選択機器scopeと現在WSをBの通常WebSocketへ結ぶ。Bで `runtime/bridge/dispatch.rs::admit` が端末用の役割を確認する。AからBへのUpgradeはB用のURIとsoda.v1を新しく組み立て、AのOriginを送らない。今回の許可はoriginやURLを保存せず接続と画面を記録する。後続のhelper工程でブラウザーoriginを、AのUpgradeで検証された値または同等の根拠に結ぶ必要がある。
- Rustの `runtime/ws/preview.rs`、`runtime/panes/hub.rs::preview_command` と `runtime/panes/work_binding.rs::BindingScope::publish_run` は現在pane/run・接続・actorを確かめ、同じrunの認証済みペインソケットから状態を読ませる。保護された返信のバッファとフラッシュは同じWSの境界を使う。
- Rustの `web/src/components/WorkspaceSession.vue` と `web/src/main.ts` が現在の実行を表示し、 `web/src/client.ts` と `web/src/machine-client.ts` は現在選ばれたWSを分ける。同じ現在接続を使う質問・表示のUIと、 `scripts/machine_question_fixture.py` に実ChromiumとOpenSSHを結ぶ試験の例がある。

## 設計への申し送り

当初の候補ID・世代から独立した短命の表示先として扱う。明示的に作り、現在のpane/run、WSと画面IDに紐づける。期限の更新と容量回収は通常のイベントと有界状態で行い、接続や対象が無い間の定期処理は作らない。別の接続の画面IDを指定しても状態を取得・変更できないようにする。後続のhelperからの接続先の検証にはAの管理originを証明できる要素を渡す。

## 実装アンカー

- A1 · 固定版 `packages/server/src/preview/PreviewService.ts::watch/unwatch/viewerList/poll`、`packages/protocol/src/preview.ts::PreviewMethods`、`packages/cli/src/commands/preview.ts`。
- A2 · `crates/server/src/runtime/panes/hub.rs::preview_command` と `crates/server/src/runtime/ws/preview.rs`。 `lifecycle.rs::ConnectionGrant::cancellation` は接続失効のwatch、`bridge/realm.rs::WeakActor::current` は機器actorの現在性を確認する。後者と `ConnectionGrant::check` は認証を照合するため、候補操作を確定する認証ガードの内側で呼ばない。
- A3 · `web/src/components/WorkspaceSession.vue` の `Client`・現在run・選択ペインと親画面の寿命、`web/src/client.ts::questionControl` の通常WSの失効・要求対応。 `web/tests/machine-pane-questions.spec.ts` と `scripts/machine_question_fixture.py` の実Chromium・実OpenSSH。
