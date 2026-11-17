# レビューガイド: actual readonly inspection runtime

## 変更概要 / 目的
実sessionと明示PJに結び付け、規約・スキルの候補一覧と選択本文を読むサービス。01-coreの読取を公開write Documentのquotaに混ぜず、必須サーバ機能へ接続した。差分が認証・Source・cache・IO owner・HTTP・終了処理の責務を跨ぎ、取消と実settlementを分けるため本ガイドを残す。

## 重要ポイント
- `crates/server/src/runtime/files/inspection.rs:20`: 非Deserialize bindingと小さいcurrent closure。actual CallerGrant/同runtime/owner/PJ-only epochを再利用し、Source→files records→work recordsの順を守る。
- `crates/server/src/auth/state.rs:224`: 非更新owner照合はcleanup専用で、grantにはしない。有効確認のたびにsessionを延命する通常認証とは分ける。
- `crates/server/src/runtime/work/records.rs:53`: 同ownerだけ退避、失敗admissionは既存cache維持。inactiveもqueued/activeのArc参照が終わるまでtableに保持し、byte/count課金を外さない（親D7/D8）。
- `crates/server/src/runtime/work/mod.rs:188`: final guard内でactual認証/状態/stop/deadline/TTL/observerを再検査。大きいDTOの準備は外、採用は小さいswapだけ、retired payloadのdropも外。
- `crates/server/src/runtime/work/owner.rs:83`: active1/queue4。observer取消・deadlineは実IO終了ではなく、cancel.settledと実pool終了までStateFiles leaseを保持。owner故障のcleanup ownershipも残す。
- `crates/server/src/runtime/work/owner.rs:274`: 自身のworker faultはjoinのfailureとして保持。外部保存faultで受けたstopは実IOをjoinして既存transportのPersistence判定へ渡す（親D9）。
- `crates/server/src/runtime/http/work.rs:24`: actual認証をbodyより先に確認し、strict current DTO/16KiB入力/固定error/no-storeを適用。WorkFailure wrapperでfilesのerror sanitizerへ混入させない。
- `crates/server/src/runtime/mod.rs:154` / `transport.rs:179`: trusted env rootsは起動時capture。workを必須生成し、work→files→他managerのactual終了を待つ。

## 処理フロー
```mermaid
flowchart TD
  H[実session HTTP] --> B[actual PJ binding / admission]
  B --> Q[finite owned queue]
  Q --> I[Core readonly IO / StateFiles lease]
  I --> S[actual IO settlement]
  S --> G[Source / files / work final guard]
  G --> R[metadata adoption / selected text reply]
  C[observer取消 / logout / PJ変更 / stop] --> X[cancel pending / active]
  X --> S
```

## 検証 / 残る範囲
server lib336+Core47+関連files16=399 unique pass、runtime対象44。25 logical negatives/32 variants、exact復元。committed外部独立release targetで恒久smoke107 unique+actual binary pass。生log/環境/hashはtest-result.mdから辿れる。全taskcheck/cross/fresh final通過。

served Vue/keyboard/focus/IME/PTYは03-ui/親の受入へ。operator/agent/machine/CLI/desktop/残移行/他OS/正式性能は未完了。候補一覧から実CLIでの有効/実行権限を推測しない。Node引継ぎ/旧互換や本体のconverterは追加していない。
