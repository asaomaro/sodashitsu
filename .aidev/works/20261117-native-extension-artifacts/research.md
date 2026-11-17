# 調査: native拡張の単一成果物配信

## 調査の問い
- Q1: 固定参照が提供する利用価値と、そのまま現在Rustへ持ち込めない契約は何か。
- Q2: 現在の実Authority／Source／app binding／script設定をどこで照合できるか。
- Q3: 単一FDのIO／stream／取消をどの所有経路へ接続するか。
- Q4: opaque scriptから成果物を開けるCSPと入力／focusの限界は何か。

## 判明した事実
- F1: 固定参照`/workspaces/sodashitsu-main-live-assistant-agents`@176b20258b2082fa92b70abebc07e08e3023caefの`packages/server/src/http/ArtifactFiles.ts:8`は推測困難な32byte tokenの単一ファイル参照、15分TTL、global128／owner8、GET／HEAD、no-store／nosniff／no-referrerとsandbox、FDを固定したstreamを提供する。同`:21`は事前lstatとopen後のdev／ino／stamp、postopen realpathを照合する。元repoは参照のみ、build／書込していない。
- F2: 同`extensions/ExtensionHost.ts:1044`はscript-html allow＋global設定、現在paneのprojectとplugin／view keyを検査し、停止時`:1188`にownerをrevokeする。古いstampはJS numberのsize／mtimeMs／inoであり、現在Rust APIの正とはしない。通常のNode FS bigintやRust Unix Metadataから正確な整数を得られるため現在契約を選べる。
- F3: 現在nativeの`crates/server/src/runtime/extensions/control.rs:39` ScreenPortsは実RunContextとDisplay/App Brokerを所有し、features→handle→stoppedを接続する。まだartifact handlerは無い。同`:79`はasync HandlerFutureなので別IO所有workerへのadmissionを足せるが、caller futureの取消だけでaccepted IOを放棄してはならない。
- F4: `crates/server/src/runtime/displays/mod.rs:203` in_paneはRegistry Authority→Source current→Modelの順に入る。`:256`は現在scriptEnabledを持つ。`apps/targets.rs:206` FaceBinding／face_bindingは現在documentのmain／viewと実admitted宣言からinstanceとavailableを返すが、display名を引数に取る現在の表示用helperであり、成果物の権限型ではない。`apps/targets.rs:21` Bindingはworkspace／tab／pane／instance/keyと現在project条件を照合する。成果物に必要な固定instance／projectのsnapshotを別の認可済みcurrent境界で得る必要がある。
- F5: `crates/persist/src/file.rs:169`はLinuxでNOFOLLOW／NONBLOCK／CLOEXEC、`:196`はopenat、`:358` ParentDirはpinned directory identityと所有者・modeを要求する。これはprivate設定／配布物のためのpolicyであり、一般project成果物に同じmode／owner制限を無条件に適用する根拠にはならない。現serverはnix0.31.3 fsを既に依存し、Linux以外のこの基盤はUnsupported。
- F6: Tokio1.54.1を使用（`crates/server/Cargo.toml:23`）。installed一次source `/home/asaomaro/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/tokio-1.54.1/src/task/blocking.rs:106`は開始済みspawn_blockingをabortできずshutdownが完了を待つと明記する。同`:124`は終了する有限blocking仕事を対象とする。timeoutしてJoinHandleを捨てるだけではaccepted IO所有／leaseの証明にならない。NFSやkernel IOの絶対時間上限は保証できない。
- F7: `crates/server/src/runtime/http.rs:41`は現在Host／Origin／queryを検査し、`:78`middlewareがbody予算・deadline・共通error形へ整える。現在artifact route無し。`:630`のfixed assetsは同middleware配下で、成果物は動的stream response／method／ヘッダーを保持する必要がある。
- F8: `crates/server/src/runtime/assets.rs:7`本体CSPはframe-src self、`:9` script frameはframe-src none。`web/src/display-frame/host.ts:28`はallow-scriptsのみでsame-originを付けず、`:43`は固定URL／nonceに接続する。`script.ts:15`のEscape captureは同document内だけで、別opaque子documentのkeydownは外側へbubbleしない。作者realmは信頼された認可境界ではない。
- F9: [CSP3 frame-src／frame-ancestors](https://www.w3.org/TR/CSP3/#directive-frame-src)と[HTML iframe sandbox](https://html.spec.whatwg.org/multipage/iframe-embed-object.html#attr-iframe-sandbox)を一次照合。sandbox originと祖先ごとの制約が必要で、子のsame-origin許可を加える理由は無い。成果物のframe-ancestors selfはopaqueな親を許可する保証にならない。frame-srcの限定pathは子のAPI通信権限を与えるものではない。
- F10: private一時HTTP／Playwright Chromium spike（`/tmp/soda-artifact-csp-research.mjs`）で本体→opaque script→opaque成果物を実起動。scriptのframe-srcを明示origin＋`/display-artifacts/`だけにし、成果物をsandbox allow-scripts／default-src none／frame-src noneにした。heading表示成功、parent.document拒否、fetch APIはHTTP到達前拒否、3 GETともOrigin header無しを観測（`csp-research.log`）。これは実native認可／stream／任意ブラウザの受入ではない。

## UIの規範
既存native FrameHostのnamed frame／明示frame focus／Escape退出と、HTML標準のiframe keyboard focus／sandboxを採る。新しいdialog／selectorを作らず既存appの作者例に開く／閉じる操作を置く。内側HTMLから外側documentへkeydownが伝播する前提を置かず、作者例のTab経路で外側操作へ戻った後のEscapeを実DOMで確認する。任意の成果物が入力を独占し続ける場合の強制退出を同realm JSで保証しない（designで限界と本体の既存操作導線を明記）。

## 影響範囲 / 実装アンカー
- A1: `crates/server/src/runtime/extensions/control.rs:39` ScreenPorts — actual contextのfeatures／handle／stopped。
- A2: `crates/server/src/runtime/apps/targets.rs:206`、`panes/source.rs` — current binding／project snapshot、guard順、通常変更の通知。
- A3: `crates/server/src/runtime/displays/mod.rs:203,256` — current script許可／global設定と失効通知。
- A4: 新規`crates/server/src/runtime/artifacts/`（未作成） — current DTO／有限参照／owned IO／FD／stream、`runtime/mod.rs:244`と起動managerでshutdown join。
- A5: `crates/server/src/runtime/http.rs:78,630`、`assets.rs:9` — GET／HEAD／method／namespaceとartifact限定frame-src。
- A6: `crates/extension-sdk/examples/app.rs:1`、`packages/extension-sdk/examples/app.mjs:1`、両SDKのcall — actual registration／app binding／display／eventを使った実作者例の起点。既存counter例を壊さず現在成果物例を作る。
- A7: `web/src/display-frame/{host.ts,script.ts}`、`web/tests/{apps-ui.spec.ts,apps-integration.spec.ts}`、`scripts/smoke` — opaque nested display／keyboard／HTTP拒否／実SDK結合と恒久入口。

## 実現性 / リスク
FD固定と限定CSPによる大きな単一ファイル表示は現依存で実現可能。open／readの競合とshutdownでaccepted blocking IOを追跡する必要があり、HTTP body dropだけでは十分でない。開いた後に同じinodeを別内容へ書き換える完全なimmutable snapshot保証はFDだけではできない。各readのmetadata再確認と、変更後は打ち切る限界を明記する。bearer所持者の単一参照readでありsession loginやOS sandboxと混同しない。

## 実装時の注意
実資格情報／稼働serverを試験に使わない。推測run／fake ConnectionGrantを作らない。Registry／Source guard中にIO／await／通知を入れない。特殊ファイルの差替えでblocking openしない。file offset共有cloneを並列streamの読み位置に使わない。作者path／token／本文のDebugやURL access logを出さない。型名の一致だけでprivate保存のpolicyを流用しない。

## designへの申し送り
現在のexact整数stamp／相対path／instance指定、事前予約と最終current再検査、取消済みopenのFD破棄、read単位の有界streamと全IOjoin、expiry／source／script設定失効、Host限定CSPとopaque子のfocus限界を数値付きで定める。成果物配信だけでtask／desktopや他OS／正式性能を受入済みにしない。

追加一次照合: `runtime/transport.rs:113`はHTTP接続のhandler／body／無応答reader込み20秒で切断する。artifactの15秒stream／5秒進行待ち上限より先に接続上限に達する場合がある。既存transport全体を成果物のために延長しない。

追加一次検証F12: T3で[現在CSP3 WebRTC directive](https://www.w3.org/TR/CSP3/#directive-webrtc)と[WebRTC仕様](https://www.w3.org/TR/webrtc/)を照合。構文はquoted `webrtc 'block'`。private HTTP／Chromium153.0.8010.12／task専用loopback UDPで実検証したところ、directive付きと無しcontrolの双方で4 STUN packetを観測（02-runtime/webrtc-research.log）。現在のブラウザでは外部通信の全経路遮断を保証できない。固定参照`docs/display.md:339,358,364`も実測のWebRTC残留と信頼した内容だけのscript-htmlを明記する。互換挙動を再現する判断ではなく、現在実測した制約を新APIの隔離保証と混同しないための照合。
