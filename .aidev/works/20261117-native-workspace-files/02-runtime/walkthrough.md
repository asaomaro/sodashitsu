# レビューガイド: actual PJファイル runtime

## 目的と境界
01-coreのdescriptor固定・stable read・競合検出保存を、actual session/Source/StateFiles/HTTPへ接続する子。新規利用向けのcurrent APIで、Node importやcompatibilityは無い。served Vue/keyboard/focusは03、全結合は親で受け入れる。

```mermaid
flowchart LR
 H[HTTP session preflight + bounded JSON] --> C[actual CallerGrant]
 C --> S[Source same-publication PJ epoch]
 S --> B[bounded scope / document journal]
 B --> Q[queue8 / active2 / write1]
 Q --> I[owned Context / Core filesystem]
 I --> P[final file checks]
 P --> G[current caller + PJ / committed]
 G --> R[rename + cleanup outside guard]
 R --> O[actual effect + known receipt]
 O --> T[manual status / no replay]
```

## 読む重点
- `runtime/caller.rs`は既存appsの実capabilityを共通化したもの。scope/document UUID自体は権限にならず、actual AuthServiceと元ownerを毎回検査する。架空WS connectionを作らない。
- `panes/source/workspaces.rs`はdocumentと同publicationのPJ-only epochを持つ。label/cwd/focus/他PJで変化せず、変更/解除/削除/ABAで再利用しない。Source publicationのBusyを恒久失効にしない。
- `files/mod.rs`と`scope.rs`はCore IO前後の現在性を検査する。guard順はSource→records。文書にはmetadata/hash/ticketを保持しtext/FDは持たない。scope同一owner/epoch/physical identity再利用でTTLを延ばさない。
- `files/write.rs`はknown/idle/writable ticketを一度だけqueueへ渡す。予約失敗は非消費。同じIDへの異なるtextも再実行しない。失効したPJの受付済み結果は元sessionのstatusで読める。
- `files/owner.rs`のchannelとpendingは共通8permit。未実行writeはwrite laneを待つ間active IO枠を使わず、readonlyを実行可能。logout/PJ変更/stopはactiveだけでなくpendingにも取消を適用する。実Contextのcommit claim後でも最終current predicateが失効を拒否すれば置換しない。
- `committed`は権限のlinearizationだけで保存成功ではない。置換/cleanupはguard外で既存Contextが所有する。`Outcome::Finished`外側のerrorと実monitorのeffect/cleanupも読み、cleanup失敗のreplacedとrename errorのuncertain effectを区別する。PendingWrite/実blocking closureのStateFiles leaseをcaller/owner待ちの取消で失わない。
- `http/files.rs`は6endpointだけ。既存Host/Origin/session規則、本文収集前/後の認証、Core strict parseを使う。finite Failureから固定errorを再生成し、任意のerror bodyを無検査で通さない。最大escaped textのためfiles routeだけBytesの上限を調整し、通常request16KiB/save3MiB+16KiBの別上限をadmitで守る。
- `runtime/mod.rs`は非optional serviceをactual依存へ結ぶ。`transport.rs`はHTTP応答後に継続する保存も実settlementまで待ち、停止待ちの期限を超えたcleanupはShared/namespaceを保持して続ける。

## 検証と制限
server lib292/related integration37のRust329 unique、実binaryのcurrent WSによるPJ設定からfiles操作・通常restartまで1scenario。重要保護31 logicalのnamed negativeとexact復元。taskcheck/crossと、committed外部独立targetのformal smoke/fresh finalの結果はtest-result/reviewへ記録する。再実行/filtered外/同じ保護の複数testを重複加算しない。

外部writerとの最終check→rename間を完全なCASにはしない。ACL/xattrs/full durability/他OS/正式性能は未受入。Git/create/rename/delete/remote/operator/task.prompt/desktop/CLI-TUI/残Vue等の上位scopeは未完了。子のAPI検証でserved UIや製品全体の完了を代用しない。
