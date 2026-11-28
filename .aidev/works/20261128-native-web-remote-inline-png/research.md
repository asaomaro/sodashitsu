# 調査 · 選択したSSH先の端末内PNG

Rust・Vueの調査は直前の配布受入コミット `16cc5e8e` の実装が対象。外部仕様と固定TypeScript版の比較は、rootが2026-11-28に行った一次照合に基づく。実機確認は実装後の検証に残る。

## 調査の問い

- 画像が既存のSSH端末に届かない箇所はどこか。Bのactor、pane/run、WS購読は何を照合するか。
- 現行のPNG・WS取引・Muxの上限はどこで守られるか。能力広告や新しい経路が必要か。
- 画面のセル・履歴・入力やフォーカスに、画像描画がどう関わるか。接続や実行が変わると、何が破棄され何が残るか。
- 画像の画素、上限、ACKと資源回収、実SSH上の再購読と入力をどの既存試験入口から観測できるか。

## 判明した事実

### PNG形式とBの端末購読

- rootが確認したiTerm2仕様では、OSC 1337 `File` の引数に `inline=1` を指定すると端末内表示になり、単位のないwidth/heightは文字セルを表す。`preserveAspectRatio=0` は指定矩形に合わせる。Base64データをBELまたはSTで終える。px/%/autoや分割転送も記載されている。 [iTerm2 Inline Images Protocol](https://iterm2.com/documentation-images.html)
- 現在の処理は `LiveSession` から `vte` のOSC処理を経て端末セルへ届く。OSC全体64KiB、厳密な `File=inline=1;size=…;width=…;height=…;preserveAspectRatio=0`、PNG48,000 bytes、辺1,024、64,000画素、配置1,024セル、1ペイン8枚。検証済みPNGから画素に不要なチャンクを除く。`RenderCache` は通常・代替・履歴の行キーに画像片を結び付ける。根拠は `crates/terminal/src/live.rs`、`third_party/vte/src/lib.rs::advance_osc_string`、`third_party/alacritty_terminal/src/term/inline_image.rs::{InlineImages,strip_metadata}`、`crates/terminal/src/render.rs::RenderCache`、`crates/terminal/src/render/images.rs::RenderSnapshot::graphics`。 [ローカル画像の検証結果](../20261123-native-iterm-inline-png/test-result.md)
- 遠隔で画像が届かない箇所は、Vue `WorkspaceSession.vue` の `inlineImages: !remote` と、Bの `crates/server/src/runtime/ws.rs::PaneSubscribe` のLinux側 `value.inline_images && shared.actor.is_none()`。`Subscribe.inline_images` は既定falseで、`terminal_commit.graphics` は省略可能。`Client` には通常購読と仮購読の2箇所に既存オプトインがあり、購読フラグが立っても画像無しのcommitを正常に処理する。根拠は `web/src/client.ts` の `pane_subscribe` 送出と `receive`、`web/src/protocol.ts::{packet,TerminalModel}`、`crates/server/src/runtime/ws.rs::{Subscribe,finish_display}`。
- Bの `bridge/dispatch.rs::admit` は現在のactorと `Role::TerminalClient`、チャネル種別で許可されたパスを確認する。`runtime/http.rs::session` はbridgeの場合に `Actor::secret()` を使用し、通常の `/api/v1/ws` はクライアントleaseを登録する。managed inspect/helperは別ハンドラーへ進む。`ws.rs::PaneSubscribe` はleaseからgrantを得て、`runtime/panes/hub.rs::Operation::Observe` がgrantと現在のrunを照合する。マシンscopeは選択したBと接続を固定し、そのBの通常端末の購読先はpane/runで選ぶ。根拠は `bridge/realm.rs::Actor::secret`、`runtime/http.rs::{session,websocket}`、`runtime/machines/scope.rs::{Scope::check,Scope::begin_channel}`。

### 取引の限界、接続の所有と広告

- Bの `ws.rs::display` は `terminal_begin` → `terminal_rows` → `terminal_commit` を同じpane/run/sequenceで送る。`finish_display` は最初に文字のcommitを1MiBフレームと取引全体16MiBの残りに収め、画像付き形式がその残りに収まる場合に差し替える。この分岐とセル上書き後の行キーは `ws.rs::tests::inline_png_commit_preserves_text_at_frame_and_transaction_limits` で検査されている。8枚到達による新画像の不受理と、既存画像を含むスナップショットの配送上限による画像省略は別の経路。
- `ws.rs::{transmit,changed}` は1取引の送信に3秒、ACKに3秒を与え、WS全体で一度に1取引だけACKを待つ。`PaneAck` はpane/run/sequenceを照合し、非応答時はソケット終了に進む。Bの `bridge/dispatch.rs::{serve,OwnedIo}` はupgrade後もpermitを持ち、actorの失効をread/write/flushで再確認する。`ws/publication.rs::Output::attach` はMuxの既存フェンスを設ける。通常端末の `ws.rs::send` はleaseを検査して送信し、同publicationの専用 `Protected` 経路は通らない。個々のpane/runと保護された物理書込みを対応付ける保証はこの経路からは確認できない。
- Aの `runtime/machines/proxy/websocket.rs::{websocket,exchange,BrowserAuthority::write}` はcaller付きscopeからWSチャネルを開き、Bのテキストを既存の有界サイズで中継する。下りのTungstenite限界は `STATE_BYTES`（4MiB + 8KiB）で、端末自身の1MiBはBが守る。MuxはDATA 16KiBとチャネルcredit 64KiBで送る。送信フェンスとブラウザー側書込みは現在のscope/caller/物理接続を照合する。中継失敗時は `abort_unsent` を行い、チャネル退役または物理drainまで追跡する。根拠は `crates/machines/src/limits.rs`、`runtime/bridge/stream.rs`、`runtime/machines/scope.rs::Scope::with_held_connection`、上記 `websocket`。
- Helloは `crates/machines/src/control.rs::CAPABILITIES` の許可名と順序を厳密に検査する。`web/src/machine-model.ts` も許可名を列挙してscope応答を解釈する。既存機能の広告を読む `MachineTransport.capabilities` は現在bindingを参照し、`App.vue` は採用・rebind時に渡し直す。初回suspendより前の能力採取は既存clientsの初期化を守るために入っている。新しい条件を能力で制御する設計なら、初回値・同scope再接続後の両方が影響を受ける。 [遠隔GitのD10・D11](../20261128-native-web-remote-git-review/decisions.md)

### 既存画面と操作の連続性

- 現在の `Client` はWS受信を順序化し、処理前と描画応答後にepochを照合する。`TerminalModel` はpane/run、継続sequence、行キー、asset参照とセル境界を検査する。ただし `Client.receive` が描画後に行う照合はACKを守る境界。すでに始めた描画が `await` 中に失効する場面に対して、同じ照合が描画自体にも及ぶとは言えない。`WorkspaceSession` のrender、`PaneView.apply`、`TerminalPane.apply` はそれぞれ非同期で、現在のpane/run・component・snapshotを参照する。根拠は `web/src/client.ts::{open,clear,receive}`、`web/src/protocol.ts::{inlineGraphics,TerminalModel}`、`web/src/components/{WorkspaceSession,PaneView,TerminalPane}.vue`。
- `TerminalPane.apply` は文字のxterm描画後に `TerminalImages.update` を呼ぶ。画像は次のアニメーションフレームで現在の `viewportY` に描く。`TerminalImages` は通常/代替の行順を使い、画像無し・pane/run変更・unmountでclearし、外れたassetのBlob URLを解放する。層は `aria-hidden` と `pointer-events:none` で、フォーカスを動かす処理を持たない。`inlineGraphics` は8 asset、各Base64最大64,000文字と8×1,024セルの総上限を検査する。`TerminalModel.retainedBytes` の現行64MiB判定は行とヘッダーが対象。画像はフレームと画像数・セル数の別の上限を受ける。根拠は `web/src/terminal-images.ts::{update,refresh,clear,paint}`、`web/src/style.css`、`web/src/terminal.ts::NativeDisplay`、`web/src/protocol.ts::TerminalModel`、`web/src/client.ts::receive`。
- `App.vue::{selectMachine,returnLocal}` はscopeを替える際に旧workspaceをretireし、`viewKey` が変わる。`restoreBinding` はruntime、profile世代、Bのinstanceを照合し、同じscopeで再接続する。`WorkspaceSession.retainedRuns` により同じrunの確定済み表示は接続待ち中も読み取り専用で残り得る。runが変われば `PaneView` の `TerminalPane :key="displayedRun"` が変わる。確定済みセルの保持と、失効した保留描画の採用は個別に検証できる。
- rootが比較した固定TypeScript `176b20258b2082fa92b70abebc07e08e3023caef` では、`packages/web/src/term/imageAddon.ts` と `TerminalRegistry.ts:335-365` が通常端末に画像描画を組み込み、addon作成ができない場合も文字端末を継続する。`packages/tui/src/image/inlineImages.ts` のIND調整は旧headlessとaddonのカーソル差に対応する。`packages/server/src/terminal/KittyGraphics.ts` の出力変換とファイル/共有メモリの転送制限はKitty入力の処理。現在のRustの画像セルの境界は上記のRust実装が定める。
- iTerm2仕様から確認できるのは端末内に表示する形式。AC-I1〜I5の操作を評価する根拠は、通常端末として扱う固定TypeScriptと、Rustの既存ローカルWeb画像層の動作にある。端末・機器の選択で開閉し、現在の出力の確定時に表示する。キーとフォーカスは通常端末・利用者の選択に従い、画像の上でも文字選択・マウス・履歴移動・入力が続く。現行ローカルE2Eは画像面の `pointer-events`、カーソル、選択、画素、スクロール、入力を観測する。 [ローカル画像E2E](../../../web/tests/terminal-inline-images.spec.ts)

## 影響範囲と実装アンカー

| 作業の候補 | 起点 | 試験の入口 |
| --- | --- | --- |
| Bの現在actorと端末購読 | `runtime/ws.rs::{PaneSubscribe,Subscribe,finish_display}`、`runtime/http.rs::websocket`、`runtime/panes/hub.rs::Operation::Observe`、`runtime/bridge/dispatch.rs::admit` | `ws.rs::tests::inline_png_commit_preserves_text_at_frame_and_transaction_limits`、`crates/terminal/src/live.rs` の `inline_png_*` |
| 有界Muxでの中継・失効 | `runtime/machines/proxy/websocket.rs::{websocket,exchange,BrowserAuthority::write}`、`runtime/bridge/dispatch.rs::{serve,OwnedIo}`、`runtime/ws/publication.rs::Output::attach` | `runtime/bridge/service_tests.rs::{Fixture::connection,Connection::open_websocket,actual_remote_ws_lease_fences_resize_and_returns_upgraded_io_permits_on_realm_close}`。Aの実リンクの出発点は `runtime/machines/scope/tests.rs::raw_with_capabilities` |
| 現在のVue購読とセル描画 | `web/src/client.ts` の仮購読・通常購読と `receive`、`web/src/protocol.ts::TerminalModel`、`web/src/components/{WorkspaceSession,PaneView,TerminalPane}.vue`、`web/src/terminal-images.ts::TerminalImages`、`web/src/App.vue::restoreBinding` | ローカル `web/tests/terminal-inline-images.spec.ts` と接続交代を扱う `web/tests/machine-workspace.spec.ts` |
| 固定配布物と実SSHで一連操作 | `scripts/machine_web_fixture.py::{main,RestartablePeer}`、`scripts/smoke_machine_ssh.py`、`web/tests/terminal-inline-images.spec.ts::pixel` | 通常ログイン、実OpenSSH、異なる文字・色を持つ同一UUIDのA/B、履歴移動、同run再購読、物理再接続、上書き・消去、同run入力と新runの隔離 |

表の `runtime/` は `crates/server/src/runtime/`。現行PTYパーサーとPNG検証は参照・回帰確認の起点になる。

## 実現性と検証時の注意

- 既存の購読フラグ・commit・中継・rendererで端末内画像を運べる。WebはPNGをBlobにするため、画像用HTTPや外部URLがなくても描画できる。既存の文字commitへの縮退を維持すれば、画像の単独上限と取引上限はそれぞれ既存の試験入口で確認できる。
- Aの通過試験では、現行64KiB creditを超える画像付きcommitが通った事実をwireで確認できる。除去対象の余分なPNGチャンクではcommitを増やせないため、上限内の有効な画像データを複数用意する。ACKはcommit適用の証拠、スクリーンショットは実画素の証拠。ACK無し、realm close/失効、B停止での資源回収は行き先を切り替える場面と分けて観測する。
- `machine_web_fixture.py` の `disconnect` は物理SSHを取り替え、BのPTYを維持する。`restart-peer` はBを再起動し、旧workspaceも外す既存試験用の手順。ペインのrunのみの交代にはUIからの停止・起動を使える。既定の非Gitモードは終了時に別の編集試験の `receipt.txt` 変更を要求するため、画像利用の試験で用いる場合はその既存終了条件と画像試験の条件を独立させる。
- 既存ローカルE2Eではホイール1回で先頭に着かなかったため、スクロールバー操作と先頭の文字マーカーを観測してから画素を確認した。SSH側でも既存キー・スクロールの実イベントを観測する。入力の確認はACKだけで済ませず、同一runのBのPTYから新しい文字が返ることを確認する。 [ローカル画像の失敗と修正](../20261123-native-iterm-inline-png/test-result.md)

## designへの申し送り

- 既存の `inline_images` オプトインと省略可能なgraphicsで、画像に対応しない接続も文字のみで動作できる。今回の要件には広告で切り替える新しい操作が無いため、Helloの追加を要しない構成を第一候補にする。能力を増やす方式を選ぶなら、同scopeの再接続後のgetterと初期suspend前の値の扱いを設計する。
- Bで通常の `TerminalClient` の購読に限って画像を許し、Aで同じWS取引を中継する構成を検討する。画像待ち・ACK待ちを含む既存境界で回収し、別端末が使える条件をテストで確かめる。Bのscope/actor、Bの現在pane/run、Vueの受信と描画中の所有を個別に確認できる試験を用意する。
- 非同期描画中の失効は設計で詰める。現在のepoch/entryをどの時点で描画と再照合すれば後着の画像を抑止できるか、確定済みの同runの読み取り専用表示と合わせて扱う。画像の有無や到着でフォーカスを変えず、上書き・消去・再購読・履歴・通常入力が同一セルモデルに従うことを受入で観測する。
