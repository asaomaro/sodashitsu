# 構造設計 · ローカル・SSH端末へのファイル転送

## アーキテクチャ概要

Vueにファイル束と入力順の所有を置き、受信サーバーに一ファイルずつの書込みと回収を置く。ローカルHTTPとBのSSH用WSは同じ `dropped_files::Broker` に収束する。Aのrelayが持つのは現在の接続とフレームの転送だけ。wire、期限、UIの結果と受け入れ基準は [design.md](design.md) を参照する。

## コンポーネントと依存関係

| 境界 | 所有・依存 |
| --- | --- |
| `crates/protocol/src/dropped_file.rs` 以下 | 既存 `FileName/DropDirectory` と、SSHのbegin・chunk・commit/cancelの独立した型。wire上限とcanonical検査を定義し、サーバーの認可や状態には依存しない。 |
| `crates/machines/src/control.rs`、`bridge/{service,stdio}.rs`、`machines/proxy/websocket.rs` | Helloの型・広告とAのWS入口。 `Scope::capabilities` から対応を判定し、`check_browser_input/large_relay_input` にファイルのフレーム・method別上限と相関検査を入れる。AでchunkをdecodeせずBへ渡す。 |
| `ws.rs` と `ws/dropped_file.rs`（新規） | 既存WSループに一画面一つの `Screen` を接続する。ファイルmethodの専用レート枠、stage、入力窓、socket終了時の取消を所有する。 `ClientLease`、`dropped_files::Broker`、`ws::publication` に依存する。 |
| `dropped_files/{ingress,storage}.rs` | `Broker` はローカル／SSH共通の排他・受信中のworker・settlementを持ち、storageが `Part` の読取りとprivate領域を扱う。入口のownerを判別するのはingress。storageは認可コールバックだけを受け取り、HTTP／WS・actorの具体型には依存しない。 |
| `web/src/{client,dropped-file,machine-model}.ts` | `Client` が接続・共通入力列・一操作の送信と結果を所有する。 `dropped-file.ts` は順序付きファイル束の検査、名前・path・貼付の変換を受け持つ。 `machine-model.ts` が対応広告を型にする。 |
| `components/{TerminalPane,PaneView,WorkspaceSession,AgentTerminalWindow}.vue` | `TerminalPane` は描画runと実textareaを所有し、 `PaneView` はrunキー付きの描画を維持する。 `WorkspaceSession` は物理接続とmachine/paneの選択、 `AgentTerminalWindow` は固定ローカルrunの画面境界を持つ。両画面のファイル操作は小さな共有composableに置き、pickerと取消のDOM、および操作固有のfocus判定を接続する。 |

## 主要インターフェース

### 受信と保存

以下の名前は責務を示す。型の公開は呼出しに必要なruntime内に絞る。

- `Broker::receive(..., Body, HttpDeadline) -> Saved` は既存のHTTP入口。
  `Broker::admit_remote(..., RemoteBegin, cancellation) -> StreamingSave` はTerminalClientの `WeakActor::owns_terminal_session`、current、grantと `Hub::conversation_scope` を通してから同じworkerを開く。begin受付時点の停止ハンドルはscope検索を待つ前にWSが保持する。
- ingress内部の `Owner::{Local,Remote}` はそれぞれ `ConnectionGrant + BindingRun`、`ConnectionGrant + WeakActor + BindingScope + deadline + 停止状態` を持つ。共用する境界は `invalidated`、`authorize_claim`、`authorize_rename`、`authorize_response`。local側は現行の `Owner::publish` と同じ二重認可を保つ。
- `storage::save` は認可を `PreparedDirectory::publish_guarded` のclaimとrenameへ別々に渡す。claimでは現在性と停止を確認してworkerのclaimを行い、rename権は消費しない。実renameでは同じrun/attach/grantと期限の下でのみ停止とrename開始を線形化する。claim後でも実rename前に停止が勝てばrenameを拒む。rename開始後の停止は成功応答を止め、保存効果の判定はworkerへ委ねる。
- `StreamingSave` は深さ2のPart列への送信口、取消ハンドル、結果通知を持つ。`finish()` に相当する操作は宣言長一致後に `Part::Complete` を一度送る。入力を閉じた場合はEOFとして停止する。workerの `Operation::wait` と `Cancellation::settled` はBroker所属の一件の監督処理に置き、HTTPやWSの待機を打ち切っても継続する。
- 既存の単一permitを受付から監督処理へ移し、workerの後処理とsettlementを待って返す。必要なguardはworker側にも保持させ、監督や応答受取の寿命だけで実ディスク作業中のslotを返す経路を作らない。起動時の回収とshutdown drainにも同じ枠を使う。
  `Saved` のパスは成功時だけ得られ、次のファイルはこの枠の解放後に受理できる。
  監督処理はpermitを返してから成功を通知するため、ブラウザーがパス応答を受けた直後の次のbeginと枠解放が競合しない。

### WSのstage

- `Screen::accept(request, lease)` は外側の検証後に同期でstage操作または非待機の受け渡しを行う。開始検索、Part列待ち、commit、失効監視は `Screen::next()` 側の中断安全な所有処理にして、 `ws.rs` の `select!` でincomingやpane更新と独立に進める。
  `next()` を再pollしてもchunkを取り直さず、受付済みoffsetや要求IDを失わない。
- 各stageはtransfer UUID、相関要求ID、宣言長・受信offset、停止ハンドルを持つ。begin受付でIDを登録し、start結果が競合しても同じstageで停止が未発効の場合だけ受信状態に進める。commit転送中やsettlement待ちでも同じIDの取消を取り扱う。新しいstageは前のworker収束後に開く。
  別IDは拒否し、現在のstageへの不正chunk・commitは停止とsettlementへ送る。待機要求への失敗通知後は直近IDと理由だけを残す。
- chunkの4枠は待機列、処理中、ACK待ちの合計。相関IDが一致する場合に枠とoffsetを確認して受け渡し、stageの処理は先頭から最大64KiBを独立した `Bytes` へコピーしてworkerへ渡す。
  Partが元の256KiBバッファを共有すると、キューとworkerに最大64KiBずつという見積りが成立しないため、sliceでbacking allocationを保持しない。各chunkの全Partを渡し終えたら小さなACKを作り、実送信まで枠を管理する。メモリはstageのdecoded最大4×256KiB、Part列の最大2×64KiB、workerが書く最大64KiB、引渡し待ちの最大64KiB一個と、上限内の解析・decode一時領域。遅いworkerを待ってWSの受信・ping・pane ACK・cancelを止める経路を避ける。
  commit受付は宣言長とACK済みoffsetを再検査する。`Part::Complete` の送信も非同期側に置く。
- `Screen::deliver(event, socket, lease)` は現在stageの結果だけを返信する。成功begin/chunk/pathはremote ownerを `publication::Authority` のファイル用subjectへ渡し、 `queue/Queued::flush` から実bridge writeまで同じ接続・run・期限と停止を確認する。パスを含まないエラーは既存の `Failure` とWSのerror envelopeへ写す。protected writeの途中で失効した場合は既存のフェンスに従ってtransportを破棄する。
- WSの通常終了、peer close、異常終了でstageのdropが取消を発行する。監督処理はstageを参照せずsettlementまで進める。確定応答の発行と、後処理で効果が確定したことは別に管理する。

### Vueの操作と入力

- 画面の操作stateはpickerの発火元、固有input、選択revision、フォーカス許容範囲と寿命を持つ。
  `WorkspaceSession::choose` の `beforeReady` は選択確認付きのジョブを予約する。
  `TerminalPane::allowed` の通常入力条件を保ち、ファイル用の現在性と最新実PTY modeは別の読み口にする。focus reportの例外は当該ファイル操作の移動に限定する。
- `Client::inputDroppedFile(pane, DroppedFileInput)` はファイル列と所有scopeを一つの `InputJob` にする。取消口はそのjobだけを示す。送信部はHTTPまたはSSHの一件receiptを返し、束の処理が順序と既知先頭列、貼付予算を決める。操作状態と結果の通知には同じjob識別を添え、古い操作の通知で次の操作を更新しない。
- 専用SSH requestは `pending` の共通上限内で管理する。専用域を接続ごとに欠番なく予約し、送信失敗も退役する。
  `pending` に無い既予約専用IDの応答だけを捨てる。取消は同じ接続へ一度送って待たず、scope失効時も受信側の収束はサーバーが担う。
- `pump` が先行入力・一回の貼付・後続入力を順番にWSへ出す。期限と明示取消は転送jobだけを外し、対象が失効した場合は `discardInput` で後続も外す。貼付の送信成立時点でtimerと取消口を閉じ、ACK確認までは送信済みとして既存の入力応答と同様に扱う。ファイルを含む画面コンポーネントが直接 `pane_input` を送る経路は設けない。

## stageの遷移

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Admitting: begin受付とUUID登録
    Admitting --> Receiving: scopeとworkerを確保しbegin ACK
    Admitting --> Retiring: ACK前の取消、失効、受付失敗、同ID入力違反
    Receiving --> Receiving: chunk入力と順次ACK
    Receiving --> Committing: 全chunk確認後commit
    Receiving --> Retiring: 取消、失効、入力違反
    Committing --> Idle: settlementと認可済みpath送信
    Committing --> Retiring: 取消、失効、保存失敗、同ID入力違反
    Retiring --> Idle: worker未生成または収束済み、残る要求を退役
```

途中の物理切断ではstageが消え、対応するworkerが存在すればBroker内で収束する。図の成功遷移では、一件のパス結果が次のbeginを許可するための確定境界になる。

## 設計判断

- ファイル用の小さなownerを置き、 `BindingScope::publish_run` と `publication` の既存の認可基盤を使う。画像の `RemoteTarget::publish_file` は一回のclaimを想定するため、ファイル保管の二つの認可箇所で再利用しない。画像のstageと保存に手を入れる範囲を避け、既存の利用口の回帰は結合で確認する。
- 一件の監督処理は既存の `OperationPool` の待機とsettlementを束ねる。画面別の書込みpoolや、返信未確認の保存を後から検索する台帳は不要。

## tasksへの申し送り

1. **保存workerの共有と認可**。既存HTTPとstorageを起点に、ファイル用owner、二段のpublish認可、共有枠と独立settlementを結ぶ。claimとrenameの間、rename後の失効、切断後の排他と掃除を局所試験し独立点検する。
2. **SSHの転送経路**。protocol型、能力広告、A/Bの制限、Bの有界stage・応答認可を結ぶ。大小caps、不正相関、begin ACK前取消、遅いworker中のping／pane ACK／取消、実送信時失効を試験し独立点検する。
3. **Vueの操作と入力**。ローカル／SSHの束、picker、未選択pane、取消、結果、貼付と入力順を一つの利用経路として結ぶ。scope失効と同じrunでの後続入力再開、遅延応答と貼付送信直後のtimer・取消を局所試験し独立点検する。
4. **隔離環境での結合と利用案内**。配布Chromium・実OpenSSH・PTYの検証、ネイティブpickerの実キー操作と通信条件の実測、Web・SSH文書をまとめる。差分全体の横断点検で既存テキスト・画像・通常入力を再確認する。
