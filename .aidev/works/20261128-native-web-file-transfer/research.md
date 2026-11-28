# 調査: 現在のローカル・SSH端末へファイルを渡して使う

## 調査の問い

- Q1. SSH先のファイルを現在の私有領域へ逐次保存するには、どの受信・認可・完了処理を再利用できるか。接続の失効や中止と書込みが重なったとき、誰が状態を所有するか。
- Q2. 一件・複数のドロップとファイル選択で、対象確定、フォーカス、20秒の入力保持、途中失敗、取消をどう成立させられるか。
- Q3. 固定参照から引き継ぐ挙動と、Rustの中継・型・パーサーに必要となる変更はどこか。サイズ、期限、メモリの制約は両立するか。
- Q4. 配布Chromium、隔離SSH、実PTYを使う検証と、サーバー側の境界・失効・回収の検証は、どのフィクスチャから始められるか。

## 判明した事実

### Q1. 受信、認可、保存

- **F1.** ローカルの `http/dropped_file.rs::upload/receive` は bridge actor があれば拒否し、通常の認証セッション、接続grant、pane/run、ファイル名と長さの各ヘッダーを検査する。`dropped_files/ingress.rs::Broker::receive` は `Hub::upload_run` で実行を取得し、`Owner::publish` で接続とrunを合わせて確認する。以下のRustパスは、明記したcrate以外は `crates/server/src/runtime/` 相対。
- **F2.** `dropped_files/ingress.rs::read_body` は本文を64KiBずつに分け、深さ2の `mpsc` で `Part::Bytes/Complete` を渡す。単一のpermitは `OperationPool` のworkerが所有する。受信全体60秒、idle 12秒、storage 75秒、取消後のsettlement待ち2秒は既存受信側の上限。`dropped_files/storage.rs::save/stream` は本文の全量を持たず、長さ一致と `Part::Complete` の両方を要求する。workerは入力が空のとき4msの待機を挟んで再確認する。受信の失効、保存の確定、応答の成否は `ingress.rs::Broker::receive/Saved::response` で別に判定される。
- **F3.** `storage::save` は同じ私有親ディレクトリ内でUUIDごとの別ディレクトリを準備し、実際のrenameに認可を掛け、同期とinventory確認後にパスを返す。回収は24時間、200件、2GiB、走査512件の既存境界を使う。200件と2GiBは保管する公開済みコピーの上限であり、一操作の受理件数と合計は別途決める必要がある。名前とパスの形は `crates/protocol/src/dropped_file.rs::FileName/DropDirectory` にあり、UTF-8のヘッダー入力最大512バイト、保存名200バイト、絶対パス4096バイト。パス区切り・制御文字などは正規化され、同名でもディレクトリは異なる。
- **F4.** SSH画像は `ws/clipboard.rs::Screen::request/accept` が接続ごとのstageを持ち、`clipboard_images.rs::Broker::admit_remote` で `Role::TerminalClient` の `WeakActor::owns_terminal_session`、actorの現在性、接続grant、workspace/pane/runで束縛したcallerを検査する。`panes/mod.rs::Hub::conversation_scope` が実行のscopeを取り、`panes/work_binding.rs::BindingScope::publish_run` がactor attachment、認証、grant、実runを同期して効果を保護する。`clipboard_images.rs::RemoteTarget` は失効・期限・明示取消を監視し、`ws/clipboard.rs::protected` は `ws/publication.rs` の仕組みで成功応答の実送信にも認可を掛ける。
- **F5.** 画像stageの `try_reserve_exact(begin.size)`、画像検査、保存時の `Vec<u8>` は画像の全量を扱う構造で、上限は16MiB。ファイル転送の結線点は画像の所有・公開の部分と、F2の既存ファイルworkerの入力である。適切な取消でもpublish到達後はコピーが残る場合がある。 `crates/persist/src/operation.rs::Operation::drop/wait/Cancellation::settled` では待ち手のdropが取消を通知し、workerがpermitを保持し、`TargetEffect` とcleanupの結果を区別する。 `dropped_files/ingress.rs::Broker::drain` は停止時に共有slotを回収する。
- **F6.** 現行の汎用HTTP中継は `http/machines/relay.rs::forward/request/body_limit` が `Bytes` extractorと約4MiBの上限を使い、requestのcontent-typeをJSONへ限定する。 `bridge/dispatch.rs::path_allowed/valid_headers` はdropルートとファイル用ヘッダーを許可していない。HTTP案は `machines/proxy.rs::forward/request_once` 自体が `Request<Body>` を扱える点を使えるが、AとBに専用の逐次受信、対象・ヘッダーの認可、応答を保護する境界が必要になる。特に汎用 `Exchange::Http` には `Exchange::Operator` が持つ画面grant/runの監視がなく、BのF1の入口もactorを拒否している。

### Q2. ブラウザーの入力、選択、フォーカス

- **F7.** `web/src/components/TerminalPane.vue::allowed` は有効・描画済み・操作可能と、端末textareaへの実フォーカスを要求する。 `canDrop` は未選択でも描画済みのpaneに成立する。端末textareaの `focusout` とwindowの `blur` はファイルのscopeを失効させ、textarea以外のフォーカスでは通常入力を許可しない。xtermのfocus reportingの `ESC[I/ESC[O` は `onData` に別扱いがある。 `PaneView.vue` はterminalを描画runでキー付けする。 `web/src/main.ts` はファイルがpane外へ落ちたときのブラウザー既定動作を止める。
- **F8.** `web/src/components/WorkspaceSession.vue::droppedFile/choose` は現在SSHを拒否する。ローカルでは未選択paneを選び、選択中にも入力順を予約できるよう `beforeReady` で `selected: Promise<boolean>` 付きのjobを渡す。描画世代、binding、選択要求、フォーカスのrevision、paneの可視性とrun、scope、blocked状態を検査する。 `AgentTerminalWindow.vue::drop` には既存の固定ローカルrunのガードがあり、入力型の変更はこの利用口にも及ぶ。
- **F9.** `web/src/client.ts::input/inputDroppedFile/inputEntry/pump` は物理接続、epoch、pane、run、描画を固定し、入力を最大32ジョブ・通常入力64KiB、1回8192バイトで扱う。同じキューに画像またはファイルの転送jobは一つ。先行入力、転送job、後続入力の順を維持する。`expireDroppedFile` は成立時刻から20秒でqueued jobを除去するかactive jobを止め、期限切れと後続入力を分ける。 `discardInput` と `setStatus/clear/view` は失効時に保持済み入力を破棄する。現状は単一 `File` とHTTPのみで、`inputDroppedFile` は `env.binding` のある接続を拒否する。
- **F10.** `web/src/dropped-file.ts::readDroppedFile` は複数とディレクトリを拒否する。 `webkitGetAsEntry()` の明示的な種別を使い、種別が分からない0バイト・MIMEなしのドロップも拒否する。通常ファイルとして選択された0バイトの `File` と、曖昧なドロップを同じ規則にすると空ファイルを退け得る。 `droppedFilePath` は保存領域の構造、UUID、禁止文字、長さを確認し、`droppedFilePaste` はシェルで安全な引用と末尾空白を適用する。 `keyboard.ts::pasteInput` が実PTYのbracketed pasteモードに従う。複数のパスは個別に4096バイト以下でも、引用・区切り・末尾空白・モードの包みを含む入力全体が8192バイトを超え得る。
- **F11.** ネイティブのファイル選択は `input[type=file][multiple]`、選択確定の `change`、変更なしで閉じたときの `cancel` を使える。既存選択がある場合、取消を0件への変更とするかはブラウザーに裁量がある。 `showPicker()` は利用者の一時的な活性化が必要。開く時点の対象を同期で記録し、確定時の `FileList` と対象を評価する設計に使える。ブラウザー仕様はウィンドウの `blur` を選択の確定・取消の合図として定めていない。 [WHATWG HTML Standard — File Upload state](https://html.spec.whatwg.org/multipage/input.html#file-upload-state-(type=file))、[showPicker](https://html.spec.whatwg.org/multipage/input.html#dom-input-showpicker)
- **F12.** APGのButton PatternではEnter/Spaceで発火し、ダイアログを開く場合はフォーカスが移動する。取消などで閉じる場合は通常は開いたボタンへ戻り、その操作が現在の作業文脈を変えるときは移動先があり得る。製品内の `WorkspaceSession.vue::closeModal/restoreOpener/choose` は要素の生存と選択・フォーカスrevisionを見る。native pickerはブラウザーに選択と取消を任せ、製品UIの開くボタン・送信取消・復帰先の判定にはこの既存パターンを使える。 [WAI-ARIA APG — Button Pattern](https://www.w3.org/WAI/ARIA/apg/patterns/button/#keyboardinteraction)

### Q3. 参照実装、中継、型

- **F13. 固定参照の一次照合結果（root確認）。** 固定TS `176b2025` の `docs/file-links.md` と `packages/web/src/term/FileTransfer.ts::runDrop/pastePaths` は、受理順の `upload.begin/chunk/commit`、確定パスを引用して末尾空白付きで一括貼付、期限内に後続ファイルが失敗した場合の確定済みprefix、失効時の破棄、20秒の入力保持を扱う。Rust側の根拠はF1〜F12とF14以降に記した。
- **F14.** `web/src/client.ts::uploadRemoteClipboard` は `Blob.slice(...).arrayBuffer()` で1chunkずつ読み、base64で送り、順に `next_offset` を照合する。通常の `control` の80ms間隔を通さない `request` を使う。 `request` はpending最大32件、通常5秒のtimeout。対象がまだ有効な通常リクエストの応答不明では `lost()` がepochを更新する。失効済みIDには上限64の `expiredRequests` があり、既知IDの遅延応答を捨てる。ファイル用にこの境界を使うなら、送信済みで結果不明になったファイル操作と、実際の物理切断・対象失効を表す処理が必要。
- **F15.** `crates/protocol/src/clipboard_image/remote.rs::Begin/Chunk/Selection` はcanonical UUID、厳格なshape、256KiB decoded・360KiB request、オフセット、正規base64を扱う。 `machines/proxy/websocket.rs::websocket_input_bytes/check_browser_input` はブラウザー上りのframeとmessageに別の上限を掛ける。現在の基本値は360KiBで、pane質問用capabilityにより上がる場合がある。 `ws.rs::FRAME_BYTES` の1MiBはAで下りbinaryを検査する境界に使われる。
- **F16.** `ws.rs::large_relay_input/client_message_bytes/parse_request` はA・Bで全体入力、個別method、JSON深さとノード数を制限する。大きな画像chunkはAで厳格な外側のshapeと相関用IDを見る。Bの `ws/clipboard.rs::Screen::accept` が内容を検査し、当該stageの不正chunkでは確定せず片付ける。現行の画像リクエスト予算はBの128件/秒、agent transferの64 parts/秒は別枠。 `machines/proxy/websocket.rs::exchange` のA側64件/秒はローカルで拒否を返す不正chunkの枠。選んだmethodの個別上限と転送枠を追加できる。現行360KiBを超える候補では、A/Bの外側の入力上限もその経路に合わせて調整が必要。
- **F17.** capabilityを使う場合、 `crates/machines/src/control.rs::CAPABILITIES` と同ファイルのHello parser/encoder、 `bridge/service.rs` と `bridge/stdio.rs` の広告、 `machines/scope.rs::Scope::capabilities`、 `web/src/machine-model.ts::machineCapabilities` が現在の型境界。RustとVueの受信側はいずれも既知値を検査する。capabilityは入口を有効にできるかの判定に使え、実際の認可はF4を必要とする。

### Q4. 確認に使える現行の足場

- **F18.** `web/tests/terminal-dropped-file.spec.ts` は未選択pane、実HTTPとPTY、保存先の引用と先後の入力、遅い保存応答、選択中にフォーカスを往復させた場合、無効ドロップでの非遷移、固定ローカルのエージェント窓を扱う。 `web/tests/machine-clipboard.spec.ts` はA/Bの隔離state、配布assetの一致、Chromiumの接続先切替、ブラウザーの送受信フレーム、Bの保存バイト、PTY出力、chunk応答を保留してからの切替を確認する。 `web/tests/terminal-clipboard.spec.ts` はテキスト優先と画像、実行・フォーカス交代時の回帰を扱う。
- **F19.** `scripts/machine_question_fixture.py::main` はA/Bのprivate stateと実PTY、切断・終了コマンドを用意する。 `scripts/smoke_machine_ssh.py::ssh_environment/Peer.serve` はAで実 `/usr/bin/ssh` を起動し、隔離された受け側のParamikoが固定の `soda bridge` を起動する。本workの隔離SSH検証は、この実OpenSSHクライアント、実Bridge、実PTYの経路を使える。
- **F20.** `http/dropped_file/tests.rs` は本文長、idle・受信全体期限、単一枠、run交代、publish前後の切断を検証する。 `dropped_files/storage/tests.rs` は実renameのガード、未完の掃除、上限と回収を試す。 `bridge/service_tests/clipboard.rs` は別画面、attachment喪失、実送信時の失効、close順序、無通信時の期限を持つ。入力結果の合否は `.aidev/conventions/e2e-observe-browser.md` のとおりブラウザーの描画または実際の送受信で観測し、フィクスチャのクライアントは前提の作成と保管状態の確認に使える。

## 影響範囲

- ローカルは現行の `Blob` POSTとprivate storageを使い、Vueの入力jobが受理順の複数ファイルと、選択・取消・部分失敗を扱う。固定ローカルのエージェント窓も同じ型を受ける。
- SSHは通常のTerminalClientのA/B接続でデータを運び、Bが既存の保管・回収を所有する。WS案ではクライアント送信、Aの中継と上り予算、Bのactor/run認可とWS応答、Brokerの逐次受信が変更点。ネットワーク境界の違いはF6とF15〜F17を参照。
- ブラウザーのファイル組立てと対象固定はローカル・SSHで共有できる。画像とテキストの既存入力は同じ入力列と実PTYのモードを引き続き使う。

## 実現性と未確定事項

| 未確定事項 | 根拠と検証手段 |
| --- | --- |
| 256MiBの受理上限と20秒以内の完了条件 | 20秒をすべて本文に使っても12.8MiB/s。base64なら約17.1MiB/sのencodedデータが必要で、フレーム等の負荷は別。256KiBを逐次応答で1024回送る場合、1回の往復と処理の予算は約19.53ms。512KiBなら512回で約39.06msだが現在の上り360KiBを超える。64KiB・64 parts/sを流用すると4MiB/s、本文だけで64秒。128件/秒を当てた理論上限は256KiBで32MiB/s。いずれも理論値。ローカル、SSHの実測では本文だけでなく対象確定、A/Bの移動、worker待機、sync、応答、貼付送信までを分けて測る。通信条件の異なる経路では20秒時点の無貼付も確認する。 |
| 送信ウィンドウ、メモリ、画面応答の具体予算 | WS案では既存サイズで逐次送信する案、同サイズで少数in-flightを持つ案、より大きい型付きchunkの案がある。前二者はAの既存最大値内に収まり、後二者は帯域遅延への余裕を増やせる。in-flightを増やす場合は受信オフセットとACKの順・失敗時の残りのリクエストを所持し、A/Bパーサー、デコード、シリアライズ、WSの `bufferedAmount`、bridge、workerの深さ2を含めてメモリを積算する。WSハンドラーが遅いストレージへの `send().await` でcancel、pane ACK、pingを長く止めないか、worker遅延を使って確認する。 |
| 接続先の失効と、公開済み・未確定の処理 | lease失効、明示取消、body切断、commit応答の消失は異なる。begin応答が戻る前の取消、chunk処理中、公開直前・直後それぞれで送信とstageが収束する必要がある。現在のstorageはpublish後の失敗をunknownとできる。残り保持時間と `current` の退役で既存の応答ID処理を使う案と、転送用の局所退役を明示する案がある。workerがslotを返すまで、pending 32件と遅延ID 64件の境界、取消のACK消失後に同じ画面で入力が続くこと、不明なcommitの再送が出ないことを確認する。 |
| 一操作に含める件数、合計、長いパス | 例として8件・合計256MiBなら最大の1件を受理しつつ、20秒に必要な本文速度はF9の単一上限と同じ。件数の妥当性、受理前に束をまとめて拒否する条件、実パスを受け取って初めて8192バイト超過が判明する場合の通知・prefix処理はdesignで決める。結合後のUTF-8バイト数をbracketed paste込みで測り、引用やエスケープを途中で切らない。 |
| ネイティブpickerのfocus/blur順と0バイト入力 | 標準の `change/cancel` と選択対象の所有を分ける。Chromiumで実際にキーボードからpickerを開き、確定・取消・同じファイル再選択・別操作後の遅延結果を確認する。Playwrightの `setInputFiles` は確定側の試験に使えるが、OSダイアログを閉じたときのフォーカス順はそれだけでは確認できない。種別が不明なドロップと通常のpickerで選んだ空ファイルは別ケースにする。 |

## 実装アンカー

| ID | 起点 | 既存処理 |
| --- | --- | --- |
| A1 | `crates/protocol/src/dropped_file.rs::FileName/DropDirectory/declared_length` | 物理保存名と絶対パス、0バイトと上限の検査。remoteのメタデータ型の土台。 |
| A2 | `dropped_files/ingress.rs::Broker::receive/Owner/Saved`、`dropped_files/storage.rs::save/stream` | 受信アダプターの先に `Part` とpublish認可の継ぎ目がある。共有slot、settlement、保管規則の本体。 |
| A3 | `clipboard_images.rs::Broker::admit_remote/RemoteTarget`、`panes/work_binding.rs::BindingScope::publish_run`、`ws/clipboard.rs::protected` | actor、認証、接続、run、期限の所有。renameと成功応答の認可。 |
| A4 | `ws.rs::Method/large_relay_input/client_message_bytes`、`machines/proxy/websocket.rs::websocket_input_bytes/exchange`、`crates/protocol/src/clipboard_image/remote.rs::Chunk` | WS案のmethod、個別サイズ、相関、デコード、オフセット。 |
| A5 | `http/machines/relay.rs::forward/body_limit`、`bridge/dispatch.rs::path_allowed/valid_headers`、`machines/proxy.rs::Exchange/forward` | HTTP案を選ぶ場合の専用のA/B境界。 |
| A6 | `crates/machines/src/control.rs::CAPABILITIES`、`web/src/machine-model.ts::machineCapabilities` | Bの広告およびAとVueでの既知capabilityの境界。 |
| A7 | `web/src/client.ts::inputDroppedFile/inputEntry/prepareFile/pump/request`、`web/src/dropped-file.ts::readDroppedFile/droppedFilePath/droppedFilePaste` | 一操作、一入力job、経路ごとの送信、保持の期限、合成貼付と通知。 |
| A8 | `web/src/components/{TerminalPane,PaneView,WorkspaceSession,AgentTerminalWindow}.vue` のドロップ・フォーカス処理、`web/src/main.ts` | 各画面のドロップ受理、選択と描画の確認、無効ドロップ時の既定動作の抑止。picker/取消の現行ファイル転送内アンカーは未実装。 |
| A9 | `web/tests/{terminal-dropped-file,machine-clipboard,terminal-clipboard}.spec.ts`、`scripts/machine_question_fixture.py`、`http/dropped_file/tests.rs`、`bridge/service_tests/clipboard.rs` | 実ブラウザーとPTY、A/Bの保存先、通信の保留・切断、サーバーの失効と結果の点検。 |

## 実装時の注意

- Bで一ファイルを開始してからworkerがsettleするまで、同じ保管領域を使うローカルとSSHの間で排他を共有する。成功を通知する場合は完全な長さとpublish後の状態を確認し、実送信直前まで対象を検査する。直列の次ファイルを開始できるタイミングを、一件のreceiptとworkerのslot解放の両方で点検する。
- `Part::Complete` を受け取る前のEOFは失敗。空ファイルは0個のデータchunkと正しい完了で成立する。別ID・別画面の入力を受けても現在の正当な転送が続くことと、当該stageに結び付く不正データで保存を中止することを検証する。
- scope失効は古いジョブと保持済み入力を破棄する。期限と明示取消では当該ジョブを止め、同じ入力先が有効な場合に後続入力を元の順で解放する。UIの取消ボタンへ移動する際は画面内で狭く特定した操作所有を確認する。通常キーは実際のtextareaフォーカスに従い、失効はその操作の終了として扱う。
- 受理後は順次送信して確定済みパスを集め、同じ所有・期限を再確認して一つの `pane_input` にする。期限内の途中失敗では確定済みの先頭分だけを対象とし、結果不明のファイルは貼付・自動再送から外す。20秒到達と明示取消では確定分も貼らない。UIの結果は「貼付」「保存済みで未貼付」「保存結果不明」が利用者に伝わるようにする。
- 実ブラウザーの合否は、AとBの実保存先・バイト、実フォーカス、ブラウザーの `pane_input` が一回か、bracketed paste包み、既存前後のキー順、改行なし、利用者がEnterを押してから実PTYで処理されたことを確認する。一つの複数転送には空ファイル、引用が必要な日本語名、同名、複数chunkを含められる。応答喪失はcommitを実行して応答だけ留める場合を含め、局所試験は期限・枠共有・容量・オフセット・cleanup・実送信境界を制御して確認する。

## designへの申し送り

- 変更点の少ない候補は、画像の認可・応答保護が使う `BindingScope` と `publication`、ファイルの共有Broker/workerを型付きWSで結ぶ方法。逐次応答に収まらない通信条件を考慮してchunkと送信ウィンドウを数値化し、実測の完了条件と、20秒で入力を解放する条件を別に定める。本文を直接streamする専用HTTPの候補は、F6に挙げたA/Bの追加認可と切断時の所有を比較して選ぶ。
- 件数・総量・8192バイトの入力予算、未知のパスが発生した場合の順序、begin応答喪失からの片付け、対応capabilityの広告と不足時の入口の扱いを具体化する。ローカル用の1ファイル256MiBを維持し、SSHでもサイズ上限と所要時間を個別に文書化する。
- ネイティブpickerを開いた対象、確定後の転送対象、通常キーの送り先を明示的に結びつける。OSダイアログの確定・取消と画面内の取消、期限、対象失効に応じたフォーカス・通知・保持済み入力の表があると実装と試験で照合できる。
