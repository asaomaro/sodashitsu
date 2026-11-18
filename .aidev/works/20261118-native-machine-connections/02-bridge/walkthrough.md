# レビューガイド: B側の実認証bridge

## 変更概要 / 目的
同じOS利用者の固定`soda bridge`から、稼働中のnative serverへprivate Unix接続し、一般Cookieを作らずに実サービスを利用するB側producer。AのSSH所有/操作先proxy/Vueは後続子で実装し、この子だけでremote機能全体の完成とはしない。

## 重要ポイント
- endpointはactual StateFiles/Flockとprivate root/recordのidentityに従属。双方のkernel UIDと同boot instanceを検証し、peerの申告だけではfactoryを得られない。root破損の実検出はbad peerと区別してactual Clientsをfaultさせる。検証のcallerが消えてもFS/通知完了まで有限monitorを所有する。
- Bridge Secretはnormal credentialと別domain/別有限map。realmsは同UID/instance/roleに束縛され、切断時にold WSを失効してからDetachedを公開する。同realmのresumeは旧WS/input grantの復活ではない。一般HTTPは従来のCookie admissionのみ。
- pure Flowのcredit/Closingとactual IO完了をmuxが接続する。physical reader/writerのjoinと、virtual service/broker IOのjoinは別の所有。Opening中のCloseやdefinitive Errorで正常な別channelを巻き込まない。summaryはSource変更とactual Closeを待ち、方向別HalfCloseでは送信を止めない。
- shutdownは受付停止→physical/virtual drain→既存broker/Auth/FileIO終結→自身のendpoint identity cleanup。正常realm ownerの同一poll完了をエラーへ読み替えない。CLIのstdinが開いたままでもpeer EOFで終了し、remote PTY停止は送らない。

## 処理フロー
```mermaid
flowchart TD
  CLI[固定 soda bridge / bounded stdin Connect] --> Check[private record / actual kernel UID]
  Check --> Listener[actual server Unix listener]
  Listener --> Hello[Attach / same boot Hello]
  Hello --> Realm[有限 realm / Bridge Secret / role]
  Realm --> Mux[有限 frame / credit / actual write completion]
  Mux --> Router[outer allowlist / private actor]
  Router --> Native[同じ HTTP / WS / broker / PTY]
  Mux --> Summary[metadata-only Source通知]
  Stop[server stop / actual namespace fault] --> Drain[realm失効 / IOとjob実join]
  Drain --> Cleanup[identity付きendpoint cleanup]
```

## 主要な変更箇所
- `crates/server/src/runtime/bridge/endpoint.rs` / `peer.rs`: private endpoint/record/namespace/OS proof。
- `crates/server/src/auth/state/bridge.rs` / `runtime/bridge/realm.rs`: ephemeral authority/期限/guard外失効とresume。
- `crates/server/src/runtime/bridge/{mux,stream,link,dispatch,summary}.rs`: 実byte transport/role/サービス接続/通知。
- `crates/server/src/runtime/bridge/{service,stdio}.rs` / `runtime/transport.rs`: actual起動/CLI/二段階drain/cleanup。
- `scripts/smoke_machine_bridge.py` / `test-result.md`: private実processと外部committed release検証。正式失敗R1/R3も保持。

## リスク / 確認したい点
Linuxのprivate endpoint slice。actual第二UID process、A SSH/proxy/current viewとの共同受入、他OS、正式PSS/CPUは未受入。単一unsafeはTokio 1.54のAsyncFd登録で、専有OwnedFdとdrop順序を局所的に説明し独立点検済み。試験の仮想clockは実拡張processを先に終了してから制御し、製品の終了期限を緩めない。
