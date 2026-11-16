# 構造設計: Node SDKの値とIO owner

## アーキテクチャ概要
Node組込みAPIだけの独立ESM package。hostへ旧adapterを挟まず、通常Node実行/Rust SDKを変更しない。Session内の単独reader/pump、1active writer、最大8Pending、1deadline timer/1cleanupを保持する。source/定義はresearch F1–F7/A1–A7、public契約はdesignに従う。

```mermaid
flowchart LR
 Author[作者 / Promise / AbortSignal] -->|call: 8枠とbyte受付| Session[Session / Pending map]
 Session -->|encoded job: 8MiB / active1| Writer[writer owner / callback+drain]
 Writer --> Host[現在host]
 Host --> Input[Readable / 8KiB chunks]
 Input --> Wire[framer / strict JSON / current envelope]
 Wire --> Session
 Session -->|resolveでcaller所有へ| Author
 Session --> Events[event32 / 8MiB / pane置換]
 Session --> Cleanup[cleanup owner]
 Cleanup --> Streams[owned streams: destroy / close / callback終端]
 Cleanup --> Stdio[stdio: pause / next turn / unref / active write終端]
```

## コンポーネント / 依存
- package.json/src/index.mjs/index.d.ts: factory connect/stdio、Session/JSONValue/hello/Event/CloseReport型、SdkError。private package/self referenceで実例からもimportできる。Node>=24、runtime依存無し。
- src/error.mjs: 固定kind/message/inspect、private service本文。任意IO error/Abort reason/native SyntaxError本文はここへ転写しない。
- src/json.mjs: 標準JSONのbounded事前検証→JSON.parse/reviver。decoded duplicate/深さ48/node65536/UTF8とsurrogate、i64/u64 BigInt/finite Number/負のゼロ、bounded encode。Nodeオブジェクトの任意hookを呼ばない。
- src/wire.mjs: 4MiB送信/8MiB−1受信、8KiB framing/current hello/result/event。partsを有限に保持して完成時だけconcatし、逐次全tailコピーによる二乗増大を避ける。受信chunkの小さいsliceが巨大backing bufferをSDKへ保持し続けないよう8KiB以下をcopyする。
- src/session.mjs: 通常Node byte streamsを所有するfactory/state。Pending/slot/byte、reader/immediate、writer callback/drain、earliest deadline/Abort、event、閉鎖原因とcleanup/report。OS固有fdには触れない。
- src/stdio.mjs: Linux fd0/1のFIFO/socket/publicSocketを検証、共通stdio claimとrelease strategyをsessionへ渡す。private _handle/destroyでFD closeを偽装しない。genericの実close strategyとは混ぜない。
- tests/とexamples/observer.mjs: codec・duplex/slowstream・listener/timer/cancel/実pipeと実Node作者例。native codec producerはextension-hostの試験用exampleとしてpublic parse_request/replyを使う。実serverは新testでNode/Rust SDK peerを通常登録して結合する。

## Public型 / 所有
Sessionの実装状態/queueはprivate。公開helloだけdeep freeze。Errorのservice、event/resultは明示accessor/返却だけ。NodeのPromise resolveはcallerへ値を移した時点とし、未poll Futureのslot保持を移植しない。GCを終了保証に使わず作者はcloseを明示する。

| 資源 | 一意のowner / 移動 | 解放 |
|---|---|---|
| 8要求枠 | Session.Pending entry（Queued/Writing/Sent/tombstone） | 送信前取消/期限、正常/late reply、closingで分類 |
| outgoing encoded8MiB（LF込み） | Queued job→唯一active writer job | queued discardまたは実write callbackと必要drainの終端。Pending枠とは別 |
| input | Readableから8KiB copy→framer parts→一つのdecode Value | current dispatch。完成行max8MiB−1、Readable buffer観測上限8MiB+8KiB |
| event32/8MiB | Session EventQueue | pop/古pane置換/explicit close。EOF/faultでは保持して排出 |
| caller result | resolve後のPromise/Value | callerが保持/drop。SDKのmap/queue budgetの外 |
| listener/immediate/deadline | Session owner（read/pump各最大1予約、期限timer1） | entry完了/closing開始。active IOのlistenerは実終端までcleanupへ |
| actual IOとcleanup | Sessionの共有cleanup Promise/strategy、active writer | genericはclose通知+callback終端、stdioはpublic読取解除+callback/drain終端。観測timeout後も保持 |

stream内部bufferやJSONの一つのdecode/標準VM一時領域は有限だがencoded budgetとheap/PSS同一値を保証しない。custom sourceの任意buffer生成はcaller transport条件であり、SDKが無制限保持を始める根拠にしない。

## 要求シーケンス
1. factoryがvalid Node版/通常byte streams/optionを確認し、IO所有後にlistenerを先に設置。hello timeout1timerでReadyまで待つ。metadataをdeep freezeしてSessionを公開。
2. callはReady/引数/Abort/slot/encoded budgetを確認しUUIDを生成、Pendingへ入れてから送信待ちへ移す。node event loop内のstate遷移なのでatomicは不要。最初のwrite呼出前だけQueued。
3. scheduled pumpは1つ、active writeは1つ。callbackと必要drainの両条件を追跡し、次jobへ進む。replyが先でもactive jobのbyte ownerは残す。closeはgeneric destructionでwriteを終端し得るが、個別Abortではwriter全体をdestroyしない。
4. QueuedのAbort/期限は未送信としてqueue/map/listener/byteを回収。Writing以降はcallerへUnknownを返しsender/listener/deadlineだけを外し、Pending ID/tombstoneはlate reply/EOFまで残す。期限は最短1timerをentry変化時だけ更新する。
5. replyは対応IDだけを除去してresolve/slot解放、late replyは捨ててその枠を回収。未知/重複はProtocol。result欠落undefinedとnullを分け、Businessを成功へ変えない。

## 終了 / event / callbackの境界
closingは一度だけ。最初に原因と分類前Pending件数をcaptureし、未知はnull、後の0件で上書きしない。Queued/Writing/Sent/tombstoneを件数に含み、reply済みのcaller PromiseとIO資源は除く。要求を未送信/Unknownへ解決しPending/Abort/期限/送信待ちを回収する。EOF/faultのEventQueueは保持、explicit closeだけ破棄。late/readable/immediateはclosing fenceを見て新規追加せず、callback内の予期しない例外も固定Internalでclosingへ入れる。

generic strategyはunique streamごとにdestroyを一度試み、既存状態とclose通知を照合する。destroy中の例外があっても他ownerの回収を試し、実close/active callback無しのcompleteを出さない。stdio strategyはSDK読取listener/予約を外しpause→next turn→public unref、writerはactive callback/drain終端まで保持する。stdin/stdoutの元FDはprocess寿命に残りmode=stdio-released。constructor失敗時もこの終端までclaimを保持、成功後はclaimを永久保持する。占有を外れた元stdioをSDKが別sessionとして再利用しない。

cleanup完了時にだけ共有closed Promiseとevent terminalを通知する。EOF/faultは既存event→fault1回/undefined、explicit closeは破棄後undefined。closeの5秒観測は同じPromise/1timerへcoalesceし、ShutdownIncompleteでもactual cleanup Promise/ownerを捨てない。stdioのclose通知だけや単なるpauseをFD closeとして成功にしない。任意stream契約違反/Node event loopやprocessの強制破棄後の存続は保証しない。

## 設計判断
- pure ESM/組込みAPIで追加runtime/bridgeを増やさず、標準JSONを限定検査する。rootのNode24/26実probeとcurrent Rust producerを検証源にする。
- public Session factoryと型宣言を分け、Nodeの所有モデルで記述する。Rust APIとの見た目一致より、Promiseへの移譲とstdio-release/streams-closeを明示する。
- reader8chunk yieldとwriter逆圧は入力起因の予約だけ。常時timer/pollを置かない。
- lifecycle resourcesをcaller結果と分け、close観測の期限でactual ownershipを放棄しない。Rust SDKの最終R1/D13で不明を0扱いした不具合を繰り返さない。

## tasksへの申し送り
T1 package/error/JSON/wire/framer+native producer interop、T2 generic Session/要求/event/cleanup、T3 stdio/public型/実Node例・pipe、T4 実server/Rust併存/作者docs/恒久smokeの順。T1–T3は重要taskcheck、T4のdocs/testsだけはcrossへまとめ、product修正があれば重要taskとして点検。16–21files見積で独立Node sliceとし、package/servicesを混ぜない。全cross/committed外部/fresh final、修正のactual負対照/厳密復元/再点検を行う。
