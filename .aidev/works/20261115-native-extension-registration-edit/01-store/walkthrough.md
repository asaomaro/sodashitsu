# レビューガイド: current登録文書の保存producer

## 変更概要 / 目的
新しい利用者の現在設定に、単一Entryの追加・置換・削除を提供する。既存の承認・無効状態・拡張実行とは独立した保存層であり、認証HTTP/画面は02-api/親統合で結ぶ。

## 重要ポイント
- `registration/edit.rs`: immutable plan。検証済みEntry、scope/ID、16件とcanonical64KiB、他Entryと配列順を保持。
- `persist/file.rs`: 同descriptor安定read。childはprivate stagingのFDを保持してno-replaceで公開し、公開nameを開き直して作成者と誤認しない。
- `persist/atomic.rs`: 所有COMMITTING内でsource条件を確認し、leaseを再検証してrenameする。CreateOnlyの確実なEEXISTだけ、以前の効果を消さずNoneへ精緻化。
- `store/edit.rs`: scope/path/identity/permission/raw bytesによるopaque version。自分のlock/tempで変化するdirectoryのlen/mtime/ctimeを除外。missing-child版を自分の作成identityへ採用できる条件を限定。
- `store/mod.rs`とserver `journal.rs`: 現在のWriteOperation/tracker契約を再利用。最終条件失敗はIO errorのまま伝え、file effect/cleanupを固定codeへの変換で捨てない。

## 処理フロー
```mermaid
flowchart LR
  A[trusted location + expected version + edit] --> B[pinned root/child + stable source read]
  B --> C[cooperative lease + version再検査]
  C --> D[immutable plan / 同値no-op]
  D --> E[private prepare]
  E --> F[owned commit + 最終source条件 + lease再検証]
  F --> G[Replace / CreateOnly]
  G --> H[cleanup + lease解放 + common outcome]
```

## リスク / 確認したい点
新しい空.sodaは後続file失敗でも残り得る。file effect noneをdirectory未作成と読み替えない。既存fileを非協調な同OS利用者の操作まで完全CASで封鎖せず、fsync durabilityを保証しない。GNU Linux以外の新規公開と他OSは未検証。HTTP/実peer/失効/結果journalの結合の穴はtest-resultに列記し、親で閉じる。
