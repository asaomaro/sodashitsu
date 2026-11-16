# レビューガイド: Rust SDK

## 変更概要 / 目的
現在hostのNDJSONを作者側で扱うSDK。sharedJSONの最大明示入力だけ8MiBへ分け、通常default4MiBを維持する。SDK26試験/実observer/実server2試験と恒久smokeを追加。現在のmethodsはfeatures/panes、Node runtimeは維持。Node SDK/package/業務servicesは親T7の残作業。

## 重要ポイント
- `crates/protocol/src/json.rs:8` と `crates/extension-sdk/src/codec.rs:8`: default入力/方向別上限。host producer replyの>4MiBをSDKで受ける。resultの欠落とnullをremoveで分ける。別JSON parser/旧wireのaliasはない。
- `crates/extension-sdk/src/runtime.rs:209`: admissionで8slot/8MiBを取得。Command→Pending→responseのslotとwriter jobのbyte ownerを分離。responseを未pollでも枠/input permitを保持する。
- `crates/extension-sdk/src/runtime.rs:493` / `:530`: writerがQueued→Writing CAS後にIO。caller drop/期限/EOFもCASが成立したものだけ未送信と呼び、Writing以降はUnknown/late replyを追跡。write中もread/deadlineは別ownerで進む。
- `crates/extension-sdk/src/runtime.rs:112` / `:397`: pane coalescingとrequired overflow、fault後event排出を分ける。IO handlesはcleanup guardが保持し、await中にguard Futureをdropしても最大1つの独立drainへ移す。Closedは実IO終了、残event/caller response Valueはそれぞれのowner。
- `crates/extension-sdk/src/stdio.rs:62`: private Arc<Restore>の2OwnedFdは交換/close入口なし。registerのunsafe境界にstable lifetime根拠を記す。両AsyncFd deregister後にflags復元→FD close→claim解放。aliasでもlive writerを早期blockingへ戻さない（D11/D12）。

## 処理フロー
```mermaid
sequenceDiagram
  participant Author as 作者のFuture
  participant Actor as coordinator
  participant Writer as writer
  participant Host as 現在host
  participant Reader as reader
  Author->>Actor: Command(slot/bytes/UUID/gate)
  Actor->>Actor: Pendingへslotを移す
  Actor->>Writer: job(bytes/gate)
  Writer->>Host: CAS Writing後、単独ownerでNDJSON
  Host->>Reader: current result/event
  Reader->>Actor: bounded packet/input permit
  Actor->>Author: response(slot/input permit)
  Author->>Author: 受取/dropでpermit解放
```

## 実結合 / 見る場所
`crates/extension-sdk/examples/observer.rs`はstdioから機能検出/3要求/event処理。`scripts/smoke_sdk.py`はstdinを閉じずclose後の実process終了/永久singletonを確認。`crates/server/tests/extension_sdk.rs`は実サーバのuser/root、認証WS接続のproject承認・新digest・失効、pane通知、有効/無効・通常restartを使う。fixture screenやSDKへの管理特権を足していない。

## リスク / 確認したい点
design点検R2のdata/IO終了の訂正は独立の第3roundを作っていない。architecture/taskcheck/crossでownership表へ具体化し点検済みだが、fresh finalでも終了時のイベント排出/response保持/実joinを照合する。他OS stdioはUnsupported、generic transportはcancel-safeかつIO/time有効runtimeが条件。Node SDK/配布/業務services/OS実機/正式PSS・CPU・latencyはこのleafの受入ではない。

最終review R1の件数指摘はD13で具体化。CloseReport.unresolvedは通常Some(n)、件数取得前異常None。finishはFuture作成前にguardへ同期captureし、未poll/途中dropの両方で既知値を独立drainへ残す。回収完了が未実行/未解決無しの証明にはならない。
