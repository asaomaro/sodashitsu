# 仕様：現在のローカル・SSH端末へファイルを渡して使う

## 概要

端末へのドロップまたは［ファイルを送る］で通常ファイルを一件から八件受け付ける。現在の対象マシンへ受理順に一件ずつ保存し、確定したパスを現在のrunへ一回で貼り付ける。利用者は送信中に入力を続けたり、送信を取り消したりできる。

## 設計方針

ローカルは現在の一ファイルHTTPを順に使う。SSHは接続済みのTerminalClientのWSを使い、ブラウザー → ローカルAのrelay → SSH先Bのbridge／serverで転送する。Aに利用者ファイルを保管せず、Bの既存ファイル保管で受信・公開・回収する。画像転送の接続所有と応答認可を使えるようにし、任意ファイルの受信データはファイル用の型とworkerに渡す。A/BのHTTP中継に新しい認可・大容量本文の経路を足す案と、画像の全量バッファに任意ファイルを載せる案の評価は判断記録に残す。

## 対象範囲

- Rustの `crates/protocol/src/dropped_file.rs` 以下の任意ファイルwire型、`crates/machines/src/control.rs` とbridgeの対応広告、`crates/server/src/runtime/{ws,machines/proxy,dropped_files,panes}` の中継・所有・入力。
- 配布Vueの `client.ts`、`dropped-file.ts`、`TerminalPane.vue`、`PaneView.vue`、`WorkspaceSession.vue`、固定ローカルの `AgentTerminalWindow.vue` と対応capability。画面操作、上限、通知、保管は `docs/web.md` と `docs/machine-bridge.md` に反映する。
- このworkの対象は、通常認証で接続済みのLinuxローカル／Linux SSHと配布Vue。リンク、ダウンロード、元パスの解決、フォルダの再帰転送、端末版の操作、新しい接続登録は要件の対象外。

## 依拠する既存の事実

Rustのserverパスは `crates/server/src/runtime/` 相対。全文脈と固定参照の一次照合は `research.md` の F1〜F20。

| 根拠 | 現在の挙動と確認箇所 |
| --- | --- |
| 保管 | `http/dropped_file.rs::receive` はローカルの認証・grant・runと長さを検査する。 `dropped_files/ingress.rs::Broker::receive/read_body` は共有候補の単一permit、64KiB×2のPart列、workerとsettlementを持つ。 `dropped_files/storage.rs::save/stream` は宣言長と `Part::Complete` を要求し、privateな一時ファイルのrenameを許可された時点だけ実行する。 `crates/protocol/src/dropped_file.rs::FileName/DropDirectory` は名前とパスを制限する。 |
| SSH所有と中継 | `clipboard_images.rs::Broker::admit_remote/RemoteTarget` はactor、session、grant、`Hub::conversation_scope` とrunを束縛する。 `panes/work_binding.rs::BindingScope::publish_run` は効果の境界でattachとrunを握る。 `ws/clipboard.rs::Screen::next/protected` と `ws/publication.rs::queue/Queued::flush` は画面の非同期作業と成功応答の物理書込を守る。 `ws.rs::large_relay_input/client_message_bytes` と `machines/proxy/websocket.rs::check_browser_input/websocket_input_bytes/exchange` にA/Bの受信境界がある。 |
| 配布Vue | `TerminalPane.vue::allowed/resetFileDrop` と `PaneView.vue` のrunキーがフォーカスと描画の所有を制約する。 `WorkspaceSession.vue::choose/droppedFile` は未選択paneの選択と `beforeReady` の入力予約を行う。 `AgentTerminalWindow.vue::drop` は固定ローカルrunを検査する。 `client.ts::inputDroppedFile/inputEntry/pump/discardInput` は物理接続とrunを固定する共通入力列を持つ。 `dropped-file.ts::readDroppedFile/droppedFilePath` と `keyboard.ts::pasteInput` はドロップの種別、保存先、実PTYのモードを扱う。 `main.ts` はpane外のファイルドロップのブラウザー既定動作を止める。 |
| 仕様と既存試験 | `research.md` F11〜F12のWHATWG/APGに従い、ネイティブinputの `change/cancel` とボタンのキーボード操作を使う。ブラウザーのfocus順は実測項目。 `web/tests/{terminal-dropped-file,machine-clipboard,terminal-clipboard}.spec.ts`、`scripts/{machine_question_fixture,smoke_machine_ssh}.py`、`http/dropped_file/tests.rs`、`bridge/service_tests/clipboard.rs` がそれぞれ端末と物理中継・失効境界の検証起点。 |

## インターフェースと上限

### 画面と入力

- `DroppedFileInput` は順序付きの `readonly File[]`、確定時刻、所有scope、描画runと最新入力modeの読み口、未選択ドロップの選択確認を渡す。ファイル束の件数1〜8、合計256MiB、一件256MiB。選択結果の全項目を受理前に検査し、無効項目があれば束全体を拒む。複製した `File` 参照だけを保持する。受理可能な件数・総量は一回の画面操作の上限で、HTTP／SSHの各一ファイルの受信はサーバーでも長さと容量を検査する。
- ドロップは `DataTransfer.items` のfile項目順で種別と `getAsFile` を取り、file項目が得られないときは `DataTransfer.files` の順で検証する。フォルダ・未取得項目・不整合を検出した束は拒む。明示的に通常ファイルと分かる0バイトとpickerの0バイトを受理し、ドロップで種別不明・長さ0・MIMEなしの項目は拒む。MIMEをファイルの内容の条件には使わない。
- 一回の操作は共通入力列の一ジョブ。既存の転送枠一つ、最大32ジョブ、通常入力64KiB、一回の `pane_input` 最大8192バイトを適用する。画面に上限と送信・完了・一部貼付・取消・失効・結果不明の状態を表示する。送信中は同じ端末名または識別を示す［送信を取り消す］をキーで操作できるようにする。

### SSHのwire

WSの既存 `{id,method,params}`／`{id,result}`／`{id,error:{code}}` を使う。Bが `dropped-file-upload-v1` をHelloで広告し、AとVueが既知値として受け取る。現在の接続のcapabilityで入口を有効にする。未対応のSSH接続では理由を表示し、Aのローカルへ振り替えない。

| method | 厳密なparams | result |
| --- | --- | --- |
| `dropped_file_begin` | `transfer_id, workspace_id, pane_id, run_id, name_base64, size, hold_ms` | `{transfer_id}` |
| `dropped_file_chunk` | `transfer_id, offset, data` | `{next_offset}` |
| `dropped_file_commit` | `transfer_id` | `{path}` |
| `dropped_file_cancel` | `transfer_id` | `{}`。取消意図の受領を表し、公開済みコピーの削除やsettlementは保証しない。 |

IDはcanonicalな非nil UUID、request IDは非ゼロu32。 `transfer_id` はブラウザーが一件ごとに新規生成し、begin送信前から所有する。 `name_base64` は現行HTTPと同じUTF-8最大512バイトのcanonical base64url（paddingなし）。 `size` は0〜256MiBの整数、 `hold_ms` は開始時の残り1〜20,000msの整数を送る。Bは受信時の単調時刻に加えて自身の上限とし、時刻同期は不要。継続メッセージには対象変更用の項目を設けない。chunkのoffsetは0から連続し、 `data` はcanonicalな標準base64、decoded 1〜256KiB。加算は検査し、宣言長を越えない。0バイトはchunkなしでcommitできる。

AはWS frame・message全体の既存上限内で、対応capabilityに限りchunkを360KiB、その他のファイルmethodを2KiBに制限する。大きいchunkは厳格な外側の形と相関UUIDを検査し、RFC形式のデータ検証はBへ委ねる。相関できる不正データはBの現在stageへ届くようにし、相関不能なbounded chunkは既存の相関ID付きエラーと上限付き拒否枠を使う。外側の壊れた入力やmethod上限超過は既存のプロトコル違反処理に従う。Bでもmethod別上限・JSON深さ12／ノード4096と厳格なparams、canonical decodeを検査する。ファイル専用にchunk 128件/秒、begin/commit/cancel合計64件/秒。既存の通常入力・画像等の予算から独立させる。結果は既存HTTPと同じパス検査（UTF-8最大4096バイト）と既存の `droppedFileReplyBytes` を適用する。

### 流量と待ち時間

- ブラウザーは1ファイルずつ `Blob.slice().arrayBuffer()` で読み、encoded chunkの送信待ちを含めて最大4件をin-flightとし、送信順のoffsetに対応したACKを照合する。HTTPは `File` をPOST本文へ直接渡す。SSHの読み取りは1 chunkずつで、次回の送信は `bufferedAmount` に当該JSONを加えて1.5MiB以下のときだけ行う。chunkの送信は毎秒112件以内に整え、通常の `control` の80ms間隔を使わない。 `commit` は当該ファイルの全chunkをACKで確認してから送る。
- Bは画面ごとに一件、受信側はdecoded chunk最大4件（処理中を含む）を持てる。WSの受信ループでは有界の非待機受け渡しだけを行い、重い待機は別の受信処理が担う。順に64KiB以下へ切り、既存の深さ2のPart列へ渡す。ACKは当該chunkの全Part引渡し後。ウィンドウ不足やworker停止を待つことでpane ACK、ping、cancelなどのWS処理を停止させない。A/Bともパーサーの一時領域やフレームは入力上限内で、ファイルの全量を保持しない。
- 20秒はブラウザーが有効な束を確定した時刻から、未選択paneの確認、先行入力、各ファイル、貼付をWSに出すまでに適用する。SSHのbegin/chunk/commit応答は、残り時間と5秒のうち短い方で各リクエストを退役する。Bのstageは自身のhold期限と既存の受信idle 12秒で終える。worker後処理には既存のworker／settlementの期限を使い、ブラウザーの解放時刻とは独立に収束させる。
- 256MiBを20秒で完了するには最低12.8MiB/sの本文速度が要る。SSHはbase64だけで約17.1MiB/sに加え1024 chunk、4件窓の理想条件でも1窓およそ78ms以内、さらに選択・入口・同期・貼付の時間が要る。これは上限で受理する条件と完了する通信条件を分ける根拠。実測では合計とbegin、本文、commit後同期と応答、最終貼付の所要時間を記録する。

## 振る舞いの詳細

### フォーカスと対象

| 操作 | 所有・フォーカス |
| --- | --- |
| ドロップ | 受付時に物理WS／epoch、SSH bindingと接続先世代、workspace・pane・run、表示世代、選択／フォーカスrevisionを固定する。未選択の同画面paneでは `choose` が元の所有を確認して対象だけを選び、 `beforeReady` で一ジョブを予約し、選択確認と描画成立後に送信を始める。操作に付随するfocusだけを許し、別操作を観測した後に復帰しても失効は取り消さない。pane外では `main.ts` が既定表示を抑止し、送信・選択は起こさない。 |
| pickerを開く | ネイティブのbuttonをEnter／Spaceでも発火可能にし、そのイベントで現在の描画runと対象・revision・発火元を同期で記録する。毎回新しい空の `input[type=file][multiple]` をその操作にひも付け、同じユーザー活性化のうちに `showPicker()`、APIがない場合は `click()` で開く。未確定の間は本文転送・入力ジョブを始めない。 |
| pickerの確定と取消 | 当該inputの `change` または `cancel` を接続・選択・runと照合する。空の `change` も取消。許す外部blurは、ネイティブ起動直後（起動から750ms以内）の一回で、可視のdocumentと開いたボタン／当該inputの所有が続く場合だけ。その一回のblur後は対応する復帰を待ち、 `change/cancel` を受けてもdocumentが再びフォーカスされるまで送信と復帰を行わない。blur/focus自体を選択終了に使わない。別の信頼されたページ内操作、所有外へのfocusin、もう一度のblur、visibility hidden、pagehide、対象喪失はいずれも操作を即失効させる。復帰のない結果は送らない。OSによるpickerとアプリ切替はblurだけで識別できないため、起動の窓と観測できる所有の継続で扱い、Chromiumで順序を実測する。 |
| 送信中・結果 | xterm textareaと当該操作の取消ボタンだけを送信中のowned focusとする。通常キー・貼付の受付は実textareaのまま。picker／取消のEnter・Space・Escape等はネイティブUIで処理し、所有操作に伴う一時的な遷移からPTYのキーやfocus reportを作らない。取消・確定・終了時は、revisionが一致しフォーカスが当該操作内にあるときだけ、引き続き有効な端末（picker取消は利用可能な開くボタンでも可）へ戻す。状態は読み上げ・画面上の表示に出し、結果表示自体にはフォーカスを奪わせない。 |

WS epoch、machine binding、workspace/pane/run、画面の選択・描画、有効な所有フォーカスは処理中も検査する。職権の異なる通常キーの受付ガードと、操作中に読む最新PTY modeのガードを分ける。 `AgentTerminalWindow` も共有するファイル操作を使い、既存の固定runと画面の寿命を守る。

### サーバーのstageと効果

`空 → begin受付／対象確認 → 受信 → commit処理 → 空`。途中失敗・取消はsettlementに移り、stageがworkerを開始済みならsettleまで新しいbeginをbusyにする。beginを受け取った時点で転送IDを画面に登録し、ACK前の取消は同じIDで対象確認やworker起動を止められる。異なるID／画面のchunkやcommitは現在のstageに影響させず、同じIDに結び付く不正なchunk/commit、順序違反、キュー超過はそのstageを中止する。待機中の要求を個別のエラーで終え、stageを失効させた直近IDと理由は一件だけ保持できる。期限や切断で応答できなくても処理とstageは収束する。

Bは現在のTerminalClient actorと `WeakActor::owns_terminal_session`、current、session/grantを確認して `Hub::conversation_scope` に固定したworkspace/pane/runを解決する。ローカルHTTPとBのSSHが既存Brokerの単一permitを共有する。workerに引き渡したpermitはリクエストやWSのdropで解放せず、workerの保存・後処理の終了まで保持する。WS切断、grant/attach、run、期限、サーバー停止、明示取消は受信を閉じ、workerの取消とsettlementを発行する。完全な長さとcommitの両方で `Part::Complete` を渡し、途中のEOFではcommitできない。

renameは `BindingScope::publish_run` と期限・取消の同一の効果境界で行う。取消とrenameを直列化し、renameの開始が先なら効果の判断と後処理をworkerが所有する。保存・inventory・settlementが確定してから成功結果を作り、begin/chunkのACKとpathの成功応答は `publication` で実送信まで認可を保つ。Bの保管責務は成立したコピーの回収まで。既存のprivate領域、UUIDごとの別ディレクトリ、24時間／200件／2GiB／走査512件を適用する。正常なキャンセルで掃除できない一時効果は既存の回収処理へ渡し、settlementが確認できない場合は結果不明とする。

### 貼付とリクエストの退役

- 各receiptの真正な保存先と現在の対象を確認してから確定済みに数える。各パスをシェルの単一引用符で囲み、内部の単一引用符を `'\''` の形（引用を閉じ、一つのバックスラッシュで単一引用符をエスケープし、引用を開く）で表し、一個の空白で連結して末尾にも空白を付ける。bracketed pasteの包みを含む最大形のUTF-8バイト数が8192以下の先頭列を構成し、越えるreceiptで後続の転送を止める。越えたファイルの保存は既知の未貼付として通知する。パス単位の切捨てだけを許す。送信直前の最新PTY modeで `pasteInput` を一度適用して実バイト長を検査し、改行・Enterを追加せず `pane_input` を一度出す。ACK確認後に貼付済みと表示する。
- SSHのファイルRPCは単調な専用u32 ID域（上位ビット1）をこの物理接続内で使い、通常要求は上位ビット0。共通pending最大32の中で最大4件、取消は結果待ちを作らず一度だけ送る。timeout・取消・scope失効では当該pendingとtimerを即外し、既発行の専用IDでpendingが無い応答を破棄する。専用域は先頭から欠番なく予約し、send失敗のIDも予約済みとして退役させる。従って先頭から最後の予約IDまでが既発行範囲となり、接続毎の最後の予約ID一つで判定できるため、遅延の長さに依存する退役IDリストは不要。未発行ID、通常ID、実際のsocket closeは既存の検査を維持する。専用IDを使い切った場合は新規転送を拒み、同じ接続で再利用しない。
- ファイルRPCのtimeoutだけで `lost()` を呼ばず、物理接続が同じならcancelを最善努力で送る。開始ACKが届く前も既知IDで送れる。送信済みcommitの応答喪失／不正なreceipt、または発行済みHTTP POSTの応答喪失は保存結果不明。後続ファイルの送信はそこで止め、照会や自動再送で補わない。ローカルの取消は進行中のPOSTをabortする。

## エラー処理

| 終わり方 | パスと後続入力 | 表示 |
| --- | --- | --- |
| 期限内にすべて確定 | 対象と期限を再確認し一回貼付。前後の入力は共通列の順。 | 貼り付けた件数。 |
| 期限内の途中失敗・送信済みcommitの応答喪失・入力長超過 | 同じ対象が有効なら確定済みかつ入力予算内の先頭列だけ一回貼付。失敗が先頭なら貼付なし。通常後続入力を続行する。 | 貼付件数、理由。判明している未貼付コピーと、結果が分からないコピーを区別する。 |
| 20秒到達・明示取消 | 貼付送信前なら確定済み分も一切貼らず、リクエストを退役する。同じ物理接続とrun・入力所有が有効な場合のみ、保持済み入力を元の順で即解放する。貼付送信が先に成立した時点でこの保持は終了し、以降は既存 `pane_input` のACK処理に従う。 | 貼付送信前の期限／取消に限り、パスは未貼付で既に保存したコピーは通常の保管期限まで残り得ること、進行中の保存結果が不明な場合はその旨を示す。貼付送信済みなら期限timerと取消入口を終了させ、後から未貼付表示に上書きしない。 |
| 対象失効・実際の接続／認証喪失 | ブラウザーは転送と保持済み入力をまとめて破棄する。別対象への再開なし。応答が遅れても更新しない。 | 現在の画面に出せる場合は対象変更・入力破棄を示す。 |
| 入口の検証失敗・picker取消 | 送信も入力保持も開始しない。 | 無効束はフォルダ、件数、容量等の理由を表示。選択取消は取消として扱い、送信エラーを出さない。 |

Bは `dropped_file_invalid`、`dropped_file_limit`、`dropped_file_busy`、`dropped_file_timeout`、`dropped_file_storage`、`outcome_unknown` を区別する。 `authentication_required/run_changed` は対象失効として扱う。Bが公開前に停止を確認できた失敗と、公開開始後など効果が確定しない失敗を別にする。遅延応答や取消ACKは、終了済み操作の貼付・状態・フォーカスを変更できない。

## ドメイン固有の考慮

元のリポジトリと固定TS、稼働サーバー・PTY・実state・実資格情報の操作を伴わず、隔離fixtureを使う。配布Vueの実ブラウザー観測とBの実保存バイトを照合する。認可・stage・共有worker・入力の所有の境界が動くため、構造と責務の分解は後続のarchitectureで決める。

## 受け入れ基準との対応

- AC1: `DataTransfer` とpickerの `FileList` を入力として、 `dropped-file.ts` の束検査、既存HTTP、SSHの型付きstage、共有storageを通す。配布Chromiumで両経路の一件と複数を発火し、ローカルHTTPはA、SSHはBの実保存先で空・空白・引用符・日本語・同名の保存バイトと順序を照合する。フォルダ・上限外の束は理由が表示されナビゲーションも送信も発生しないことを確認する。
- AC2: 保存応答の `path`、実描画の入力mode、送信前後の実キーを `Client::pump` と `pasteInput` へ入力する。ブラウザーのpane_inputが一回、引用と順序・末尾空白・実bracketed paste設定が正しく、利用者のEnterまで実行されないことを確認する。二件目の確定失敗・commit応答の欠落・8192バイト超過も先頭列の貼付と結果区別を観測する。
- AC3: ブラウザーのepoch、binding、選択・フォーカスrevision、描画runとBのactor・grant・scope・実runが入力。 `inputEntry/discardInput`、`BindingScope::publish_run`、`publication` で、切替・切断・失効・run交代・物理書込直前の失効の前後を試し、古いパスやキーが別対象に出ないこととsettlementを確認する。
- AC4: 確定時刻、ファイル長・offset・in-flight数、workerの進行とleaseを期限・流量・排他の入力にする。256MiB境界、有限のバッファ、local/SSHの排他、遅いworkerでもping等を処理できること、begin ACK前のcancel、20秒で既知パスも出さず同じrunのキーを解放し後処理が進むことを試験する。速い経路と絞った経路を実測し、プライベート保管の期限・回収は文書と境界試験で確認する。
- AC5: `terminal-dropped-file`、`machine-clipboard`、`terminal-clipboard` と隔離接続fixtureを起点に、配布assetのChromium・実OpenSSH・Bの実bridge・PTY、ブラウザーが送ったフレームと描画を観測する。選択中と送信中の切替、切断、run交代、20秒、commit実行後の返信喪失、通常入力・テキスト・画像pasteを調べる。容量、標準base64、offset、宣言長、回収と枠の境界はRust／Vueの局所試験を併用する。
- AC-I1: 端末面のdragイベントと `［ファイルを送る］` を起点に、送信中・貼付済み・失敗がVueの可視状態と読み上げで区別できること、pane外のfile dropはURLも選択も変えないことを確認する。capabilityを広告しないSSH接続も入力にし、非対応の理由が表示され、A/Bのどちらにも転送要求が出ないことを観測する。
- AC-I2: 新規inputの `cancel/change`、取消ボタン、選択／run変更を入力として、picker取消は本文を送らず、明示取消はパスなしで同じrunの保持入力だけ解放し、失効は保持入力ごと破棄する。遅い応答、begin ACK前取消と取り消した操作の新しい結果更新なしを確認する。
- AC-I3: TabとEnter／Spaceからfile pickerを開き、実選択、結果の読み上げ領域、textareaへの通常入力までをキーボードで通す。OS chooserの確定・Escape取消・同じファイルの再選択を実Chromiumの表示環境で確認する。Playwrightのfilechooser/setInputFilesは確定の自動検証に用いる。
- AC-I4: `focusin`、documentのfocusとvisibility、選択の完了、picker結果を所有scopeに入力し、未選択ドロップとpickerの取消・完了で有効な復帰先に戻ることをDOMで観測する。選択または結果を遅らせ、利用者が既にフォーカスを移していれば奪わないことを確認する。
- AC-I5: xterm textareaのキー・通常の貼付イベントとpicker／取消ボタンのキーを入力とし、共通の有界列とowned focusで扱う。UI操作のキーが実PTYへ入らず、転送前後に同じrunへの入力が続くことをブラウザーのフレームと実PTYで確認する。
