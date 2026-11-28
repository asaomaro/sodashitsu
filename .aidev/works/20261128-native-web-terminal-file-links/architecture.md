# 構造設計: 端末のファイルを開き、取得し、元の場所を使う

## アーキテクチャ概要

[設計](design.md)のAPI・画面・公開状態を、対象側のファイル操作と、接続元Aが所有するSSH輸送に分ける。直接接続時は同じ対象側処理が公開HTTPへ返す。SSH先Bがパスと対象runを確認して操作を受け付け、Aは自身の接続と送出だけを所有する。D9の取消と送出結果の区別、D10のlookupと固定FDの分離を構造に反映する。

```mermaid
flowchart LR
    Web["配布Vue / nativeセルと入力FIFO"]
    A["直接のHTTP入口 / SSHの接続元A"]
    S["対象側サービス / パスと操作の所有"]
    Lookup["既存OperationPool / cwdとmetadata"]
    FD["既存IoOwner / 保持FDのopen・stat・read"]
    Reaper["専用opener worker / spawn・子回収"]
    Web -->|"小型JSON・一回GET"| A
    A -->|"直接: 同じruntime / SSH: Bのactor"| S
    S --> Lookup
    S --> FD
    S --> Reaper
    S -->|"直結HTTPまたはBの専用mux"| A
    A -->|"公開HTTPのwrite・flush"| Web
```

## コンポーネント / モジュール

表の「追加」は実装予定の名前。既存のアンカーと区別する。

| 配置 | 追加する責務 | 依拠する既存部品 |
|---|---|---|
| `crates/protocol/src/terminal_files.rs` | JSONの候補・対象・用途・結果、固定エラーと上限。HTTPの出入口で同じ型を使い、PTYやファイルIOに依存しない。 | `crates/protocol/src` の現行UUID・DTOの構造。公開shapeは設計「インターフェース」。 |
| `crates/server/src/runtime/terminal_files/{mod,lookup,opener,download}.rs` | 対象側のアクション台帳、権限の捕捉、lookup、ローカルで開く処理、保持FDから本文を出す処理。 | `panes/mod.rs::conversation_scope`、`panes/work_binding.rs::BindingScope::publish_run`、`panes/owner.rs::BindingRun`、`pty/src/linux/observation.rs::working_directory`（F8–F9、A4）。 |
| `crates/persist/src/operation.rs` と `crates/artifacts/src/{file,io}.rs` | lookupには既存 `OperationPool` をそのまま使う。固定FD側は既存 `SelectedFile` と `IoOwner` に絶対パス入力の分岐を足す。 | `OperationPool::with_limit/start`、`SelectedFile::open_with/stat/read`、`IoOwner::open/stat/read`。F11–F13、D10。 |
| `runtime/http/terminal_files.rs`、`runtime/http/machines/relay.rs`、`runtime/machines/terminal_file_download.rs`、`runtime/bridge/dispatch.rs` | 直接の認証済み経路、A/B共通の限定JSON、Aの取得GETと専用チャネル、Aの停止・輸送観測をつなぐ。 | `http::session/receive_body/bounded_body`、`machines::Handle::pin_current`、`machines/scope.rs::Pin`、`bridge/dispatch.rs::admit/serve`、`machines/src/control.rs::ChannelKind`（F14–F16、A7）。 |
| `runtime/transport.rs` と `runtime/bridge/{stream,mux}.rs` | Hyper接続へ取得専用の書き込みguardを取り付け、Bではmuxの実書き込みまで所有を伝える。 | `transport::serve/HttpDeadline`、`MuxStream::install_send_fence/abort_unsent/retired`、`mux::PhysicalWrite`、`ws/publication.rs` のfence寿命（F15、F16、F23）。 |
| `web/src/terminal-file-links.ts` と既存 `terminal.ts`、端末コンポーネント、`client.ts`、`machine-scope.ts`、`dropped-file.ts` | nativeセルから候補を作り、現在の描画・run・接続と操作を結ぶ。既存の表示設定、共通端末UI、入力FIFOを使う。 | `protocol.ts::cells`、`NativeDisplay`、`TerminalPane.vue`、`WorkspaceSession.vue`、`AgentTerminalWindow.vue`、`Client::inputDroppedFile/prepareFile`、`MachineTransport`（F6、F17、A1、A3、A9）。 |

対象側のサービスがServer runtimeの認証、PTY、橋のactorと二つの既存IO部品へ依存する。FS部品が受け取る値はパス・実体検査値・期限と取消だけで、逆向きの依存を作らない。Aの専用輸送は小型JSONの通常中継を共有するが、本文を `machines/proxy.rs::request_once` の全量応答へ渡さない。

## インターフェース / データモデル

- 追加する `TerminalFileService` をLinuxの `runtime::Shared` から参照する。 `TargetGrant` はworkspace/pane/run、当該ログインのverifier、`ConnectionGrant`、`BindingScope`、SSH時の `WeakActor` と対象PTYのcwd probeを結ぶ。既存の `Hub::conversation_scope` が通る `panes/hub.rs::report_read` の稼働slotから、runと `Handle::directory_probe` を一緒に捕捉して `BindingScope` 経由で渡す。probeはエージェント報告専用の `report_origin` と分け、普通のshellにも設定する。OSやネットワークの待機はgateの外で行い、現在性の最終判定、状態遷移と送出判定だけを既存gateで囲む。
- 追加する `LookupJob` は単一候補または有界一括を `OperationPool::with_limit(2).start` で開始する。満杯は即 `busy`、待ち列なし、5秒。workerは `Context::deadline/ensure_live` と、必要な場合だけ `ObservationProbe::working_directory` を使い、ホーム相対の展開・URI検査・種別・実体照合を行う。返す `ResolvedEntry` は論理名、正規化名、種別、検査値、必要なサイズの値だけ。 `Context` や借用FDは返さない。lookupはmetadataとOSの実効ユーザーの読取り権を候補として確認し、本文用FDを開かない。256 MiBはdownload用prepareとGETで適用し、大きい通常ファイルのlocal open候補には適用しない。保持FD用Stampはdownload上限内の通常ファイルだけに持たせ、GETでIoOwnerが実体と可読性を再検査する。サービスは二つの稼働取消ハンドルを追い、リクエスト消滅時にも `Cancellation::settled` まで実収束を監視する。
- `IoOwner` の専用インスタンスは4稼働・8待機、1回5秒。追加予定の `open_absolute` は論理絶対パス、正規化済み絶対パス、期待する通常ファイルの検査値だけを受ける。既存内部walkに絶対パス成分列を渡し、Linuxのコロンやバックスラッシュを `RelativePath` の契約変更なしに扱う。元の論理名が同じ正規化名を指すかも `SelectedFile::stat` の絶対パス分岐に含め、既存のFD・成分・ctime・リンク数照合と併せてread前後で確かめる。別の実体を開き直さない。中間ディレクトリはLinuxの `O_PATH` で検索権を使い、一覧の読み取り権を追加条件にしない。最終成分はまず `O_PATH|O_NOFOLLOW` のFDから種別・実体を検査し、通常ファイルと一致した保持FDだけLinuxの `/proc/self/fd` 経由で読取り用に開く。実際に開けたFDも照合する。 `/proc/self/fd` を利用できなければ失敗を返し、元pathを開き直す経路へ移らない（F24）。 `RelativePath` と既存artifactの経路は現契約を保つ。クォータはlookupを加えて最大6件のFS blocking。openerの専用4ワーカーは別枠。
- 対象側の `ActionEntry` は準備中・受付済みの `TargetGrant`、用途、locality、実体検査値、状態・期限・停止信号を持つ。 `ActionReceipt` はterminal状態と現行の所有照合に必要な識別子だけを残す。準備・稼働枠と終端枠は設計の64件ずつ（WSごと各8）。枠と重い参照はそれぞれ実収束の時点で解放し、終端記録にFD、PTY、run leaseを残さない。受付を照合できなければ未知とし、取消済みの履歴を作らない。
- Aの `RelayDownload` はscope・物理接続・action ID・callerで確保する同時4本の枠を持つ。最初は対象確認待ち。Bの専用応答の内部ヘッダーで確認した三つの対象UUIDと所有WS IDを登録してから公開HTTPを開始する。Aに残す `RelayObservation` は、同じキー・対象に結び付くA自身の輸送結果だけで、終端16件・60秒。Bの受付・ファイル・軽量記録は複製しない。status/cancelの応答はBの `state/code` とAの `transport` を別に保つ。

## 処理フロー / シーケンス

### 端末操作の受付とopener

1. HTTPは通常認証、入力上限、経路、現在WSを検証して対象のrunを捕捉する。SSH経由ではAのcallerと現在pinに加えてBの端末actorを確認する。lookupで得たパスはその時点の候補として扱い、準備と消費で現在性を再確認する。元パスの確認も同じlookupを通る。
2. 起動の受付前に専用4枠の一つを取り、reaperがリクエストを引き受ける。最終FS照合をlookupで終え、reaper自身が短いrun・認証・取消gateを使って `prepared → accepted` を確定する。gateを抜けてから同じreaperが一回の `spawn` と子の観測・回収を担当する。受付より先に取消が成立した場合はspawnしない。
3. HTTPは結果通知だけを受ける。 `Child` を送信せず、HTTPキャンセルと子の所有の間に移管点を置かない。受付後のreaperは起動argv、子、4枠のpermit、軽量な状態通知先だけを残し、Shared・StateFiles・WS/runのleaseを解放してから起動を試みる。公開応答の2秒待機と子の観測は設計の状態表に従う。引き渡し後は子の終了を回収し、公開の `handed_off` を変更しない。

### SSHのダウンロードと取消

```mermaid
flowchart TD
    Pending["GET開始 / Aは対象ヘッダー確認待ち"]
    Transfer["検証済み対象を登録 / AとBで本文転送中"]
    Tail["Bは送出済み / Aは最終flush前"]
    Sent["Aの最終flush成功"]
    Wait["期限内で対象の確認を待つ"]
    Match["Aで所有者・対象・WSを照合"]
    Stop["Aの送出を止めて同じpinでBへcancel"]
    Defer["Aは止めず同じpinでBへ照合を委ねる"]
    Keep["不一致を拒否 / AとBの送出を止めない"]
    Pending --> Transfer --> Tail --> Sent
    Pending -->|"取消"| Wait
    Transfer -->|"取消"| Match
    Tail -->|"取消"| Match
    Wait -->|"対象を確認"| Match
    Wait -->|"未確認"| Defer
    Match -->|"一致"| Stop
    Match -->|"不一致"| Keep
```

- AのGET開始からBのヘッダー確認まではチャネル確立を含めて5秒。Aでまだ対象未確認ならcancelはその絶対期限までだけ待ち、一致するまでAの停止信号を出さない。検証済みの対象・WS不一致ならAで拒否する。確認できなければ同じpinでBの既存照合に委ねる。Aで一致を確認できた取消はBの応答の成否と無関係に、Aの書き込み停止を先に確定する。
- JSONのcancelは既存のhandler全体10秒を使う。対象を待った後も、Bへ既定8秒を新たに加算しない。通常中継のcancelに限り `min(通常中継の8秒, handler開始から9.5秒までの残り)` を適用する絶対期限の引数を足す。時間が足りない場合はB結果を不明とし、同一所有者・対象について確定したA自身の停止を返す。受付済みの中継ownerはHTTPの待機が終わってもチャネル回収を続ける。
- bodyは保持FDの既存readを1回ずつ使い、AもBも下流の需要分だけ進める。Bの送出とAの送出は別に終わる。Bが `sent` を記録した後にも、A側のwrite/flushが未完なら照合済みcancelで止められる。

### 実書き込み・最終flush・停止の所有

- 追加する `DownloadWriteSlot` を、TLS確立後に呼ばれる `transport::serve` の入口でHTTP1 IO wrapperとRouter extensionに共有する。直接の取得とAの公開取得では、認可して受け付けた一件がguardを登録して `Connection: close` を返す。通常応答はslotを使わない。対象側のrun・WSと、A側のpin・caller・停止信号をそれぞれのwrite/flushに結び付ける。
- 追加する `GuardedIo` はguard登録後の `poll_write`、vectored write、flushを非同期poll境界で検査する。本文 producerは成功した最終データと総数が既知長に一致した時点で `produced_all` を残す。空ファイルは受付時に記録する。Hyperが `poll_frame(None)` を呼ばずBodyを破棄する経路も扱い、この印を持つ自然なDropと未完了のDropを分ける。HTTPバイトを解析し直さない。
- `sent` の確定には `produced_all` に加え、専用close応答でHyperが内部write bufferを送り終えて呼ぶwrapperの `poll_shutdown` における、直前の内側の最終flush成功を要する。guardの停止と最終flush成功を同じ状態で順序付ける。ヘッダーだけの応答も同じ経路を通る。Bodyの終了、単なる `Connection.await == Ok`、TCP/TLSの既送出だけで `sent` を作らない。ブラウザーの保存完了はここから推定しない。
- Bも同じ `GuardedIo::poll_shutdown` 内で、`produced_all` があり、内側の最終flushが `Ready(Ok(()))` を返した一箇所で `sent` を確定する。Bの内側の成功条件は `MuxStream::poll_flush` の `outgoing_empty`（送信待ち0、送信中フレームなし）。確定後の内側の `poll_shutdown`、HalfClose/Close、`retired` または物理リンクのdrainは後始末として同じ所有者が続ける。fenceは専用チャネル割当て時に取り付け、本文受付時に `OwnedIo` のactor確認に加えて対象run・WS・期限・停止を有効にする。強いfence所有は後始末の実収束まで続く。A→BのGETにも既存のpin/caller物理fenceを付ける。
- 取消や失効は未送信を止め、mux側は既存の `abort_unsent` とclose規約に沿って後始末する。部分フレームで既存規約が物理リンクを閉じる場合は、そのownerの終了まで待つ。すでにTLS・SSH・OSへ受理されたバイトは回収できない。HTTPとmuxの枠は、結果を通知した時点ではなく、守っている接続やストリームが実際に収束した時点で解放する。
- runtime停止時は受理口を最初に閉じ、lookup、本文、Aの輸送に取消を伝える。既存の `transport::finish_services` にlookupの実収束、`IoOwner::shutdown`、ダウンロードの接続・mux枠の収束を組み込む。公開停止期限に達した場合も既存drain ownerが後始末を所有する。openerは未受付だけを失効させ、受付済みの試行や子をkillせず、起動後の独立reapのためにサーバーの停止を待たせない。

### Vueの表示所有と入力所有

既存の `NativeDisplay` と共有端末UIで表示側の候補・操作revisionを捕捉し、現行の表示・run・接続epochにだけ結果を関連付ける。modal自身は許可し、普通の端末入力の禁止と別のguardで判断する。同じ現在性で一回のanchorまたはopenを起こし、選択変更は元のbindでの取消につなぐ。元パス確認は実ファイルとURIだけの分岐を持つ一個の入力ジョブに置き、既存FIFOの20秒と引用を使う。全件の照合が成立したときだけ元パスを貼り、不成立時に内容があれば同じジョブがcopierへ進む。

## 設計判断

- D10の二つの枠は、実在する `OperationPool::start` のcallbackと既存 `IoOwner` の固定コマンドに合わせた。cwdをcoreへ持ち込む汎用callback、常駐の別FSエンジンと、readのたびに別lookup枠を消費する方法は採らない。
- openerは専用reaperが受付から子回収まで持つ。TokioのHTTPタスクに子を持たせると切断が処理所有に影響し、サーバー全体のjoinに含めるとGUIの寿命が停止を塞ぐ。この二つを避け、結果だけを公開する。
- CORS、URL調整、32 KiBを超える本文全量などで汎用relayを広げる代わりに、既存の現行pinと専用HTTP/muxを共有する。Aに置くのはAが止められる輸送とその観測で、Bのファイル権限や受付をAで復元する台帳は置かない。
- Hyperの本文生成と物理書き込みの成功は別の観測である。取得専用close応答と既存のtransport flushを利用すると、HTTPの再パースや普通のWS送信規約を変更せずに境界を確認できる（F23）。生パス、action ID、cookieを運用ログに記録しない。

## tasks への申し送り

一つの利用機能を、依存順に次の5作業へ分ける。別workやsubworkに分割しない。

1. 端末が示す候補と元パスを確かめる。strict DTO、物理runの捕捉、lookup2枠、対象台帳、絶対パス用のSelectedFileと同じ論理名の再照合。権限・枠・取消を独立点検する。
2. 同じマシンで開く。locality、用途照合、起動前検査、受付とreaper4枠、結果と陽性／陰性の実opener fixture。受付前後と停止の所有を独立点検する。
3. 別マシンから取得する。直接HTTPから専用SSHを結び、Aの対象照合・取消・結果、Bのfence、最終flush、収束を検証する。切断とflushの順序、別target/WSの拒否、B送出後のA取消を独立点検する。
4. 配布Vueで候補を開き、取得し、手元のパスを端末へ渡す。通常端末と専用窓の所有、設定、キー、anchor一回、リンクmodalと入力FIFO、元パスかコピーの選択を独立点検する。
5. 一連操作の配布受入と利用手順。実Chromium・OpenSSH・PTYと隔離openerで正しい実体、遅い転送、切替、キー入力、失効を確認する。文書と検証追加は全体点検に載せる。Rust検証はAGENTS.mdに従って既存release targetと `--locked`、保存した正対照バイナリを使う。
