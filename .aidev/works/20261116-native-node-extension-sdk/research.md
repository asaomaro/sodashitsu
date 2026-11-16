# 調査: Node SDKの現在wireとIO所有

## 調査の問い
- Q1: 現在hostのwire/値/方向別上限とSDKが利用可能な機能は何か。
- Q2: NodeのJSONで大整数・UTF8・不正scalar・重複keyをどう観測できるか。
- Q3: Node streamの逆圧/取消/終了とstdioの実終了は何を保証するか。
- Q4: どのNode/配置/依存で実装し、どこで実host/Rustと結合検証するか。

## 判明した事実 / 現在コード
- F1: `crates/extension-host/src/request.rs`のparse_requestはmethod非空/64scalar/256bytes、optional idは数値か非空String、paramsは省略またはobject、unknown keys拒否。reply.rsのsuccessはresult欠落/Some(null)を分け、failureはerror{code,message}、診断はext.error。rootが定義を直読済み。Node側も現在shapeへ直接接続でき、旧wire adapterは不要。
- F2: `controller/ports.rs` Features.helloはtype/v/runId/extension/allow/onUnresponsive/methods/events/display/limits。projectだけrootあり。methods<=64/events<=8・各ASCII識別子64bytes、displayは64KiB/深さ46等でvalidateされる。NoServicesはext.features/ext.panesとext.hello/result/error/dropped/panesを広告。管理要求はNDJSONに提供しない。OwnedEventはdisplay.action/closedのpane再検査と64KiB制限。root直読済み。
- F3: `flow/mod.rs` OUT_QUEUE_BYTES=8MiB（LF込み）、reply::outbound_limitsはJSON8MiB−1。`lines.rs` DEFAULT_LINE_MAX_BYTES=4MiB、line UTF8/CRLF、hostの通常入力は変わらない。rateは50request/sec/burst100、input2MiB/sec/burst8MiB。Node SDKの上限を決めてもhostの制約は残る。
- F4: `crates/protocol/src/json.rs`はcurrent standard serde_json Value、default入力4MiB/明示max8MiB・出力8MiB/default深さ48/nodes65536。visitorはi64/u64/f64を受け、key重複を拒否する。現coreをNode processへ直接importする入口は無い。`sodactl`のdebugはframe/line診断だけで、JSON packet producerのCLIは無い（src/main.rs root直読）。
- F5: Rust SDKの`codec.rs/runtime.rs/stdio.rs`とdocs/extension-sdk.mdは同じ現在wireを実装済み。request8slots/8MiB、読取line8MiB−1/8KiB chunks、reply保持8MiB、event32/8MiB、pane置換、late reply/tombstone、closedと保持dataを区別する。Rust Futureの未poll結果にslotを保持する仕組みはNode Promiseへそのまま移せない（言語上の所有の違い。Node APIの所有境界はdesignで明示する）。Rustの終了レポートはSome件数/不明Noneへ最終reviewで訂正済みで、不明を0と断定しない。
- F6: repoのNode packageは`web/package.json`だけで、engines >=24/private/type module。JS SDKは存在しない。PATHはNode26.13.1、保持された`/home/asaomaro/.nvm/versions/node/v24.22.2/bin/node`も使用可能。両版で実probeを行った（probe-node-unref-result.txt）。rootは固定参照/元repoへ変更していない。
- F7: 現在の手書きNode peerは`fixtures/process/server-extension.mjs`、Rust SDK製実例は`crates/extension-sdk/examples/observer.rs`。実serverのSDK結合は`crates/server/tests/extension_sdk.rs`、共通client/login/WS画面はextension_common/mod.rs、承認/有効のcurrent changeはextension_controls.rs。realuser/project/root・現在digest・実WSの同session grantを使い、fake screenを必要としない。rootが該当codeを直読済み。

## 外部一次資料 / 実probe（rootが直接確認）
- [ECMAScript JSON章](https://tc39.es/ecma262/multipage/structured-data.html)のParseJSONは重複keyを上書きし、primitive用reviver contextへsourceを渡す。従ってJSON.parseだけでは現在hostと同じ重複key拒否にならない。JSON.rawJSONで数値tokenを出力できるが、不正値/構造/標準Unicodeの検査は別途必要。原典の25.5.2/25.5.4と実probeが根拠。
- Node24.22.2/26.13.1の実probeでu64最大/i64最小をreviver source→BigInt→rawJSONとして値を維持でき、negative zeroも明示tokenで保持できた。fatal TextDecoderで不正UTF8拒否、ignoreBOM:trueでBOMを残し、不正surrogateはisWellFormedで検出できる。duplicate keyはJSON.parseが上書きした（probe-node.mjs / probe-node-unref-result.txt）。これらは実現性の最小確認であり、SDK codecの実装/正式試験ではない。
- [Node24.22.2 stream原典](https://raw.githubusercontent.com/nodejs/node/v24.22.2/doc/api/stream.md)のBuffering/write/pause/finishedを読んだ。highWaterMarkは閾値で厳密memory capではない。writeのfalseはdrain待ちを要求し、callbackはそのchunkの処理後に非同期で呼ばれる。pauseは保持bufferを捨てず、readable listenerがある場合に挙動が異なる。SDK自身のbyte計数/単独writer/読取chunk制限が必要（設計材料）。
- [Node24 process docs](https://nodejs.org/docs/latest-v24.x/api/process.html)（閲覧時表示24.22.3）のstdio節は、pipeがPOSIXで非同期/Windowsで同期となり、files等は同期writeとなる場合を説明する。試験対象のGNU Linux pipeと、generic stream/他OSの受入を区別する。
- [Node24.22.2 bootstrap source](https://raw.githubusercontent.com/nodejs/node/v24.22.2/lib/internal/bootstrap/switches/is_main_thread.js)のgetStdout/dummyDestroyはstdoutのFDを実closeせずcloseイベントだけを通知し得る。getStdinはpipeをnet.Socketとして作り、pause後のreadStopをnextTickへ遅延する。stdout.destroyのcloseだけをSDKのFD解放証明にしてはいけない。SDKへprivate _handle操作を持ち込まない。
- [Node24.22.2 socket.unref原典](https://raw.githubusercontent.com/nodejs/node/v24.22.2/doc/api/net.md)はイベント系で他に参照がなければprocess終了を可能にする操作と説明する。FD closeの意味はない。実probeではpause/現在write callback/setImmediateだけの案が、stdinを開いたままだとNode24で3秒timeoutした（probe-node-result.txt、finallyで実childをkill/reap）。public socket.unrefを追加した案はNode24/26ともstdinを開いたまま自発終了し、stdout flush/stderr markerを確認した（probe-node-unref-result.txt）。
- [Node24.22.2 AbortSignal原典](https://raw.githubusercontent.com/nodejs/node/v24.22.2/doc/api/globals.md)はabort理由がany、aborted事前確認/once listenerを推奨。SDKの診断へreasonを無条件転写せず、listener除去と期限を所有する必要がある（設計材料）。

## 影響範囲 / 見積
独立Node package（package metadata、json/wire/framer/session/stdio、公開型、unit、実例）、native producerの試験fixture1、server SDK結合1、smoke/docs/親進捗で約16–21product filesを想定。Rust SDK/hostの通常動作は変更せず、SDKと実peerの結合に絞る。新Rust bridge/Node runtime変更は不要と見込むが、最終配置/依存・API/所有はdesignで決める。

## 実現性 / リスク
Node組込みだけでIO/crypto/timeout/Abort/JSON primitive sourceを扱える。別のJSON engineやnpm runtime dependencyが必須とは確認されていない。JSON.parse前のbounded検証（重複/深さ/node/標準scalar）、大整数・floatのJavaScript表現、encode時の不正/循環値や任意getter/toJSONの扱いはdesign/codingで具体化し、手製の旧JS正規化を作らない。

stdio解除をOS FD closeと混同しない。普通のowned streamsを破棄してcloseを待つ場合と、process共通stdioをpause/未完write追跡/占有解除する場合を、public reportで明示する必要がある。timeoutした観測だけでcleanup完了を通知しない。custom stream内部bufferと取り出したPromise値はSDKのencoded queue予算と分ける。

## 実装アンカー
- A1: `crates/extension-host/src/request.rs` parse_request / `reply.rs` success/failure/outbound_limits / `controller/ports.rs` Features/OwnedEvent — current producer/consumer・scope・advertisement。
- A2: `crates/protocol/src/json.rs` Limits/visitor/encode とSDK codec.rs — 方向別上限/strict標準Value/None-null。Node用JSON相互運用のnative producer fixtureは新規（現在CLIに存在しない）。
- A3: `crates/extension-sdk/src/runtime.rs` gate/response/event/cleanup、stdio.rs / docs/extension-sdk.md — Rust側は参照のみ。Nodeと同じPromise所有を仮定しない。
- A4: 上記のNode24 exact stream/globals/net/bootstrap一次資料とprobe-node.mjs/probe-stdio.py — Node固有の逆圧・解除・数値表現。
- A5: `fixtures/process/server-extension.mjs` / `crates/server/tests/extension_common/mod.rs` / `extension_sdk.rs` / `extension_controls.rs` — 実Node/Rust/realgrant・現APIでのuser/project承認/有効・失効。
- A6: `web/package.json`（Node>=24・TS5.9.3）、新規NodeSDK package（配置はdesign決定） — 既存package発見結果とpublic作者向け型。
- A7: `scripts/smoke` / `.aidev/config.yml`（現在19入口、timeout420）、前work external driver/env — 新恒久入口/committed外部独立target・最終review。

## 実装時の注意 / designへの申し送り
方向別default4MiB/host output8MiB−1を維持し、bounded inputが標準JSONの意味を変えないようにする。新SDKはNode>=24の候補が現環境と整合し両版でprobe可能だが、正式対応版/機能検出/未対応時のerrorは仕様へ書く。軽量なpure ESM+型情報+組込みIOだけの案を検討する。

新Node packageの値表現、request/event API、queue/permit/callback/timer/Abort所有・戻り値と終了report、genericとstdio、実例/fixture/親残scopeを確定する。JS自身の無制限な任意stream/payload生成や解決済みPromiseのcaller保持までSDKの実heap保証としない。各節の事実と、ここに記した設計案/未確定事項は区別する。

## design中の追加実probe
Node24/26とも実stdout pipeへ2MiBをwriteするとfalse/queued2097152でcallback未完了の間にも20ms timerが進み、host側read再開後にcallback/process終了した（probe-backpressure.py / probe-backpressure-result.txt）。Linux pipeでread/期限と遅いwriteを独立に進める実現性の確認で、SDKの実装/正式性能受入ではない。

## coding中の一次補足
JSON encodeで任意hookを呼ばないため、rootが[Node24.22.2 util.types.isProxy原典](https://raw.githubusercontent.com/nodejs/node/v24.22.2/doc/api/util.md)を追加直読。Proxy/revoked Proxyをprototype/own key照合より前に拒否できる。getter/toJSON/Proxy trapの起動回数0をNode24/26で検証し、Proxy guardを除く単一変異ではactual fresh import試験が失敗した。A4に無かった追加API照合としてunplanned lookup1を記録する。

## T2でのNode IO一次補足
rootが同じstream原典のread(size)節を直読し、size未満ではEOFまでnullとなることを確認。読取はread(min(available,8192))に具体化して短いhelloの待合せdeadlockを避ける。また[Node24.22.2 events.addAbortListener](https://raw.githubusercontent.com/nodejs/node/v24.22.2/doc/api/events.md)と実Node24関数sourceを直読。stopImmediatePropagationに妨げられず一度通知し、Disposableで解除できる安定APIを採用する（globals以外の追加API照合としてunplanned lookup累計2）。

- T4補足: 現在HTTP/lifecycleのgrant検証をrootが追加直読。接続header欠落はInvalidInput/400、存在しない接続UUIDはUnauthorized/401、同sessionの実接続だけConnectionGrantを取得する（crates/server/src/runtime/http.rs change / lifecycle.rs ConnectionGrant::check）。最初のfixtureは403を仮定して失敗したため、存在しない接続の401を明示検証へ訂正。追加探索1、coding累計unplanned_lookups3。
