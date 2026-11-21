# 調査 · Webプレビューの手動ヘルパー

## 調査の問い

手動接続の資格と寿命を固定TypeScript版で確認する。現在のRust版で、AのブラウザーのOrigin、A/Bの接続、表示許可をどこで照合できるか調べる。

## 判明した事実

- 固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` の `PreviewService.helper` は明示された現行viewerを引き、別clientが使用中なら拒否する。`work` は同じclientの期限を30秒延ばす。`helperGone` と `removeViewer` は双方の接続と開いた配信を回収する。`viewerList` の `helper` は画面に返す時点の接続状態。`packages/cli/src/commands/preview.ts::helper` は認証済みクライアントで一つのviewerを選び、その応答に含まれる表示Originを後続ゲートウェイに渡す。`preview.work` と `preview.ready` はアプリ配信側の工程で使われる。
- `runtime/http.rs::valid_origin` は、Originが届いていれば `runtime/tls.rs::Access` の現行許可リストで検査する。ヘッダーの無い通常CLIも使える。TLS設定の既定ポート443にはポートありとなしの値があり、実Chromiumは省略した値を送る。Originは認証済みWS upgradeの観測値であり、同じ認証を持つネイティブクライアントの実行元まで証明しない。
- Aの `runtime/http/machines/relay.rs::websocket` の手前にも同じ `valid_origin` が掛かる。`runtime/machines/proxy/websocket.rs::exchange` はBへ固定の `ws://machine.invalid/api/v1/ws` を生成し、ブラウザーOriginを現在は引き継がない。Bの `runtime/bridge/dispatch.rs::admit` は物理Actorと専用チャネルを照合し、固定のHTTP Hostに書き換えてから通常ルーターに渡す。Bの内部HostからブラウザーOriginは得られない。通常公開HTTPヘッダーとB専用チャネルのメタデータを区別できる。
- Bの `runtime/machines/scope.rs::begin_channel` は現在のリンクのTerminalClient realmを開く。`open` はAの認証owner、機器epochとSSH peerでscopeを再使用する。同じAセッションの一つの機器接続へ複数のWSを開くと同じB Actor、別のAセッションは同じ物理SSHでも別realm。いずれの場合もB内のWS leaseは別々になる。`panes/preview.rs::ViewerOwner` は画面の元WSの `ConnectionGrant` とBの `WeakActor` を保持する。`Viewers` に現行run、更新期限、合計32件の枠がある。
- `lifecycle.rs::ConnectionGrant::publish` はClients、`auth/state.rs::with_current_session_owner` は認証のロックをそれぞれ保持して実際の返信を書き込む。二重の `publish` は同じロックを取り直す。ログアウトでは保存待ちに入る前に認証が無効になるため、接続終了の通知だけでは有効性を判定できない。`bridge/realm.rs::WeakActor::with_attachment` も物理peerのロックとrealmの借用を持つので、同一の物理Actorのロックを取り直さない必要がある。`ws/publication.rs` にローカルの送信とBの物理mux書き込みを既に区別する処理がある。
- `crates/sodactl/src/machines.rs::Server::connect/open_scope` が現行 `SODA_SESSION`、CA、接続先URL、選択機器の物理ID、Aの通常routeを扱う。`crates/sodactl/src/handoff/socket.rs::Socket::connect/call` は同じログインでのWS upgrade、固定サブプロトコル、要求ID、上限と期限を扱う。既存の実Chromium/OpenSSHフィクスチャは `web/tests/machine-pane-questions.spec.ts` と `scripts/machine_question_fixture.py` にある。

## 実装と検証のアンカー

- A1 · `runtime/http.rs::valid_origin/websocket`、`http/machines/relay.rs::websocket`、`machines/proxy/websocket.rs::exchange`、`bridge/dispatch.rs::valid_headers/admit`。Aで観測した値を、同じB WSへ結ぶ箇所。
- A2 · 固定版 `PreviewService.helper/work/helperGone/removeViewer`、Rustの `runtime/panes/preview.rs` と `panes/preview/viewers.rs`、`panes/work_binding.rs::BindingScope::publish_run`、`ws/publication.rs::Authority`。登録、期限、両方のWS認証、現行run、物理書き込みを揃える箇所。
- A3 · 固定版 `packages/cli/src/commands/preview.ts::helper`、Rustの `sodactl/src/machines.rs::Server` と `sodactl/src/handoff/socket.rs::Socket`、先行のブラウザー表示と実OpenSSHの隔離フィクスチャ。管理接続とCLI JSONの共通部を使う箇所。

## 設計への申し送り

現在の機器WSに有界なOriginを通す案と、Origin取得専用の新設チャネルを比較した。利用者が実際につないだWSの値を保持できる前者を選び、その専用メタデータをWS以外で受け付けない。CLIに接続先アプリの情報は渡さない。通常の公開WSにOriginが無い場合は通常操作を維持し、ヘルパーが利用できる表示許可の条件を設計に置く。

ヘルパーと表示許可の所有の照合には、共通のClientsと認証のロックを1回ずつ使う。Bは同じ物理SSHに属する両Actorを、その共通peerのロック1回で確保する。同一Actorなら終了状態の借用も1回にする。Aでの終了は既存リレーがB側の対応するWSを閉じて伝える。Bの物理切断は既存の物理peerを直接検査できる。
