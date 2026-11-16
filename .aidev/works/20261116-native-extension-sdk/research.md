# 調査: Rust SDKの現在wire・IO・結果所有

## 調査の問い
Q1: hostが実際に送受信するhello/result/eventと上限は何か。Q2: 再利用できるcodecと方向別limitは何か。Q3: 取消・部分write・期限・EOF/終了とstdioを安全に扱えるか。Q4: 実例/既存Node回帰とfile数をどう切るか。

## 判明した事実
- F1: host requestはmethod必須のString（非空/64 scalar/最大256bytes）、idは任意のnumberか非空String、paramsは省略可能object。unknown fieldを拒否し、native JSON parserで重複key/不正UTF8/非有限値等を拒否する。SDK自身の相関IDをUUID stringで生成することは現在wire内で実現可能。根拠 `crates/extension-host/src/request.rs` RequestId/parse_request（root直読）。entityのUUID規約はAGENTS。SDKがcaller指定IDを受ける必要はない。
- F2: successはtype=ext.result/id/ok=true、resultはSomeの場合だけ入る。None（field欠落）とSome(Value::Null)は異なる。failureはok=false/error:{code,message}、IDなしの壊れた行への診断はext.error。根拠 `crates/extension-host/src/reply.rs` success/failure/bad_line。RustでOption<Value>をserdeDeserializeするとnullと欠落を同じNoneにし得るので、wireのremove("result")で区別する必要がある（設計材料）。BusinessErrorはString code/messageを持ち、body/Debugへの無条件転写は避ける（ports.rs BusinessError）。
- F3: helloはext.hello/v=1/runId/extension/allow/onUnresponsive/methods/events/display/limits。extensionはuserのid/scope、projectだけrootが追加される。Features.validateはmethods<=64/events<=8、各識別子ASCIIで64bytes以内、ext.features/ext.panesを要求。displayは64KiB/深さ46等で検証し、helloのdisplayはfeatures/scriptEnabled/limits。根拠 `controller/ports.rs` Features.validate/hello/result、NoServices。
- F4: 製品のNoServicesが現在広告するmethodsはext.features/ext.panes、eventsはext.hello/ext.result/ext.error/ext.dropped/ext.panes。ext.panes通知はtype/panes、ext.droppedはtype/count。追加のtrusted service eventはOwnedEvent経由のdisplay.action/display.closedで64KiB以内・paneの再検査がある。generic callは新しい権限を作らず、未広告/未提供methodはhostでunsupported。根拠 `controller/ports.rs` NoServices/OwnedEvent、`controller/pump.rs` request分岐/Pane通知、`flow/outbox.rs` dropped_notice。
- F5: 拡張→hostはlineBytes=4194304、50request/sec、2MiB/sec、outQueueLines512等をhello.limitsで広告。host→拡張はOutbox8MiBでnewline分を含み、reply::outbound_limitsのJSON上限は8MiB−1。根拠 `controller/ports.rs` EXT_LIMITS、`flow/mod.rs` OUT_QUEUE_BYTES、`reply.rs:30` outbound_limits。
- F6: native JSON coreは入力最大4MiB、出力最大8MiB、default深さ48/node65536、最大深さ64。現Limits.validateは入力上限4MiBより大きい明示値も拒否する。hostの有効な>4MiB replyをSDKで読むには、この一般codecの明示入力上限を8MiBへ対応させ、通常host向けdefault4MiBを維持する必要がある。既存consumerはLimits::defaultかより小さい明示inputを使う。根拠 `crates/protocol/src/json.rs` constants/Default/validate、`protocol/tests/native_json.rs:153` default境界、rootのconsumer参照検索（request/registration/state/trust/controller/HTTP）。SDKだけに別のJSON parserを複製するより共有が適する（設計材料）。
- F7: 既存LineReaderはdefault/max4MiBでstrictUTF8、CRLF、blank行、overflow後のdiscardを扱う。pushはsegmentを追加するため、呼出し側がqueueをboundする契約。host inbound向けで、SDKの逆方向8MiBをそのままnewすることはできない。根拠 `crates/extension-host/src/lines.rs` DEFAULT_LINE_MAX_BYTES/new/push/next_item。方向別consumerが違うため、SDKに8KiB chunkと8MiB−1上限の小さいframerを置く案（変更案）。
- F8: host側はrunごとに固定pump、ID/Outbox/workerを所有し、effect ownerがscope/失効を再検査する。SDKのcaller取消だけでhost仕事が未実行とは断定できない。process停止はsignal/reap/pipe実drainを所有し、EOFと明示stopは異なる。根拠 `controller/pump.rs` module comment/process_request、`process/linux.rs:283` stop loop、`process/io.rs` cancellation/SharedInput、`process/mod.rs` Process。SDKに自動mutation再送や偽screenは不要。
- F9: 現fixture server_peerはBufRead.lines/serde_jsonで手書きhello/3要求（features/panes/ext.approve拒否）/通知を処理する。fixtureの無制限linesを製品SDKへコピーしない。実製品serverとの結合fixtureは `crates/server/tests/extension_common/mod.rs`、`extension_runtime.rs`/`extension_registrations.rs`にある。現在実Rust/Node起動・承認・失効はnative親で検証済みだが、SDK製peer自体はまだ存在しない。根拠 `extension-host/src/bin/fixture.rs:267` server_peer、該当server tests。
- F10: 現workspaceはRust1.100/edition2024、tokio1.54.1、nix0.31.3、serde_json、uuid/getrandomを既に使う。SDKを新crateにしてprocess/storeを引かず、protocol(json)と必要なIO/runtimeだけに依存可能（構造案）。根拠 `Cargo.toml`、`crates/extension-host/Cargo.toml`、`crates/server/Cargo.toml`。actual performanceは未測定。

## 外部一次資料 / stdioの実現性
rootが2026-11-16にページと実installed sourceを直読した。
- [Tokio stdin 1.54.1](https://docs.rs/tokio/latest/tokio/io/fn.stdin.html): blocking readの別thread実装で、そのreadは取消不能、runtime停止を遅らせ得る。exact版URLは最初toolから開けなかったが、latest表示が1.54.1であることと `/home/asaomaro/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/tokio-1.54.1/src/io/stdin.rs` の同じ記述を確認。
- [Tokio AsyncFd 1.54.1](https://docs.rs/tokio/latest/tokio/io/unix/struct.AsyncFd.html): Unixのpipe等のpoll可能なFD、nonblocking設定と安定したFDのownershipが必要。Dropまで登録を所有する。SDKのGNU Linux stdioは、safeなOwnedFd clone/nix fcntl/unistd +AsyncFdで取消可能なread/writeを作る案。stdioはprocess共通資源なので単独ownerとflags復元、constructor失敗/明示終了の検証が必要。各APIのcompileと実pipeはcodingで確認する。
SDKのgeneric transportは所有したAsyncRead/AsyncWriteを使い、blocking stdinを内部で黙ってspawn_blockingして終了を偽装しない。非Linux stdio helperの実対応/実機検証はnative親T11へ残す（generic transportの型とOS固有入口を区別する）。

## 後続Node SDKの予備調査（本workでは実装しない）
PATHのNodeはv26.13.1、保持されている `/home/asaomaro/.nvm/versions/node/v24.22.2/bin/node` も存在する。Node24でJSON.parse reviverのsource/JSON.rawJSONを使い、u64最大値をBigIntとして値を変えず再encodeできる小さい実probeが成功（node24-json-probe.txt）。[ECMAScript JSON章](https://tc39.es/ecma262/multipage/structured-data.html#sec-json.rawjson)も開いたが、Node SDKのcodec/数値/duplicate key/AbortSignal/backpressureの詳しい採否は次workで一次資料を再照合して決める。新JS engine/旧JS quirksの実装ではない。

## 影響範囲 / file見積 / scope分割
Rust SDK: 新crateのwire/framer、client/actor/event、Linux stdio、unit/実pipe/実例、workspace/lock、sharedJSON codec、実server SDK peer検証、smoke/docsを合わせ約18–22product files。Node SDKは独立約10–12filesを見込むため同時に実装せず別work（D2）。現在workは単独で検証可能なRust側へ限定した。SDKのrequest/byte/event/timer上限とpublic APIはdesignで決める。

## 実装アンカー
- A1: `crates/protocol/src/json.rs` Limits/parse/encode、`tests/native_json.rs` — sharedJSONの最大明示入力/defaultの分離。通常defaultを増やさない。
- A2: `extension-host/src/request.rs` parse_request、`reply.rs` success/failure/outbound_limits — producer/consumerの現在shapeと数値/欠落result。
- A3: `controller/ports.rs` NoServices/Features/OwnedEvent、`pump.rs` pane通知 — hello/features/eventsと権限境界。
- A4: `extension-host/src/flow/mod.rs/outbox.rs`、`lines.rs` — 方向別byte/queue/framingの材料。host inboundのlimitをSDK都合で黙って拡張しない。
- A5: 新crate予定 `crates/extension-sdk`（まだ存在しない）、Cargo.toml/lock、installed tokio/nix source — API/IOの実装起点。
- A6: `extension-host/src/bin/fixture.rs` server_peer、`server/tests/extension_common/mod.rs`、`extension_runtime.rs`/`extension_registrations.rs` — 実SDK peerの結合試験（testadapterと製品NoServicesを区別）。
- A7: `scripts/smoke`/`.aidev/config.yml`、前leafのexternal-smoke-driver.py — 新SDK入口を恒久化しcommitted外部独立targetで検証。既存18本を維持。

## 実装時の注意 / designへの申し送り
parser/frameにdefaultと最大許可を分け、片方向の4MiBをもう片方向8MiBの処理で増やさない。Some(null)とresult欠落を混同しない。caller取消はqueuedとwrite開始後を区別し、ID/permit/late replyを所有して自動再送しない。read/write/期限を互いにblockしない固定ownerを使い、stdoutへ作者ログを混ぜない。idle時に周期busy pollを増やさない。Queue/Future/responseの外へ移るownershipと、SDKが保証するencoded byte上限/実heap/PSSを混同しない。
公開APIの型、queue budgets、eventのpane coalescing/required overflow、call timeout/明示shutdown、FD flags復元/stdio singletonとOS別入口はdesign/architectureで確定する。現行Rust実例だけでpackage/Node SDK/business servicesや他OSを完了にしない。rootが一次sourceの確認を継続し、独立contextは内部点検だけを担う。
