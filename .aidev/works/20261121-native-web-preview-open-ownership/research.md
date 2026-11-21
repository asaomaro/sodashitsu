# 調査 · 開発Webアプリの準備依頼

## 調査の問い

固定TypeScript版はどの状態を現行とし、準備と実表示をいつ区別するか。現行Rustの候補・画面・ヘルパーから、入場と送信の所有をどう結べるか。

## 確認した実装

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `packages/server/src/preview/PreviewService.ts::open` は登録済みの候補と一件に決まる表示先、現在のヘルパーを選ぶ。上限は16件、準備期限は確定から25秒。管理ポートを検査した後、候補世代と表示・ヘルパーが同じことを再検証する。利用者への `view_opened` は、その後のブラウザーの `ack` で確定する。
- 同 `work` は現在のヘルパーだけにまだ渡していない依頼を返し、渡したことを記録する。空でも応答して再取得で重複準備を作らない。`clientGone`、`removeViewer`、`helperGone`、`invalidate` はそれぞれの所有が終わると依頼を回収する。`authorize` は後続の実通信入口で候補世代と表示・helper・依頼の期限を照合する。
- 同 `packages/server/src/composeServer.ts` の `blockedPorts` は自分の管理ポートとTypeScript側のセッションディレクトリーに公開された管理ポートを検査する。Rust `runtime/panes/preview.rs::Registry::register` が現在の管理待受を拒否する。先行Rust作業の `preview` CLI/Hubは自分の管理待受以外の既知の一覧を保持していない。今回の準備に使う候補は現在Rustが許可した登録と同じものに限る。
- 固定版の `composeServer.ts` 内のペインソケットの `preview.open` は同じペインに限定し、接続が閉じると取り消す。通常の認証済みWSは `packages/server/src/surface/methods/preview.ts` から同じ集合を使う。今回は通常WSで準備までを検証し、ペイン内の開くコマンドはブラウザーでの確定と一緒に結線する。
- Rust側 `runtime/panes/preview.rs::Registry` に候補の世代があり、`viewers.rs` は現行表示先と同じrun、helperのID・30秒と現在のWS接続を保持する。`Registry::select` は候補ID、現在対象、期待世代を照合する。`HelperProof` と `ws/publication.rs::Authority` はHubの現在性を物理送出まで保持できる。表示元とhelperの資格はすでに `ConnectionGrant::publish_pair` と `bridge::realm::WeakActor::with_shared_attachment` で同じ `Clients`、認証・物理peerのガードに入る。Aのログインが別ならB realmも別だが、同じ物理peerは同じガードで照合する。
- `crates/server/src/auth/state.rs::with_current_session_owners` は複数の現行メモを一つのロックで読み、所有の寿命を更新しない。`Target::with_preview_snapshot` は現在のネイティブ文書と実行の所有を分け、同じrunのPJ設定変更を失効に使わない。元のWSの終了をBに中継する境界は先行手動ヘルパーと同じ。

## 実装と検証のアンカー

- A1 · 固定版 `PreviewService.open/work/abortOpen/clientGone`、`composeServer.ts` の `blockedPorts`、Rust `crates/protocol/src/web_preview`、`runtime/panes/preview.rs::Registry::select`。候補、準備期限と容量、取得と枠の保持を揃える。
- A2 · `runtime/panes/preview/viewers.rs`、`runtime/panes/work_binding.rs::BindingScope::publish_preview_pair`、`runtime/lifecycle.rs::ConnectionGrant`、`runtime/bridge/realm.rs::WeakActor`、`runtime/ws/publication.rs::Authority`。一台の確定、同一peerの複数WS、閉鎖と物理Egressを再利用する箇所。
- A3 · `crates/server/src/runtime/bridge/service_tests/preview.rs` の物理muxゲート、`runtime/panes/tests/preview_fixture_backend.rs`、`web/tests/machine-preview-helper.spec.ts` と `scripts/machine_question_fixture.py`。実Chromium・既存SSH・別ログインの配布CLI、応答前の確定値、監視アプリを観測できる。

## 設計への申し送り

依頼の永続化や専用サーバーは固定版にも無い。Rustでも同じHubの有界状態に置くと、候補世代と表示先・helperが変わる順序を共有できる。依頼元、画面、ヘルパーの各資格を含めて送信まで確認する場合は、現在の2接続の順を保ち、同じ物理peer、realmまたはWSの資格を重複してロックしない。送信未着では既存の期限に従って同じ依頼を回収する。

固定版のCLI `packages/cli/src/commands/preview.ts::pause` は250msで仕事を取りに行く。今回の範囲では要求したヘルパーにのみ未取得の依頼を返す。軽量性に関わる実運用の通知・周期は、ゲートウェイを起動する次段階で既存WSの待機や更新を参照して決める。
