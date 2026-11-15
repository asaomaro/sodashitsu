# レビューガイド: タブ/ペイン操作

## 変更概要 / 目的
現在のnative sessionのタブ追加/分割/閉じる/焦点/名称/タブ順/比率/拡大を、保存ファイル編集なしに認証済みAPIから操作する。既存Vueの空間UIは後続。Node版の移行/互換コードは含まない。

## 重要ポイント
- `crates/domain/src/operations.rs`: current Edit→validated Changeの純粋計画。背景のcloseでglobal focusを奪わず、兄弟昇格で残存UUIDを保つ。全state置換要求を受け取らない。
- `crates/server/src/runtime/panes/topology.rs`: 既存の単一Hub actorがaccepted intentを所有。plan/preflight→launchまたはstop/reap→save→publish/slot同期。caller切断後も継続する。
- 保存失敗は既存faultを維持し、新しい構造を成功として公開しない。削除対象は既に停止していることがあるため、エラーを副作用なしと偽らない。

## 処理フロー
```mermaid
flowchart LR
  HTTP[認証済HTTP] --> Hub[既存Hub queue]
  Hub --> Plan[有効な候補と差分]
  Plan --> IO[生成または回収]
  IO --> Save[現在stateのCAS保存]
  Save -->|成功| Publish[状態通知とslot同期]
  Save -->|失敗| Fault[生成rollback・fault停止]
```

## 主要な変更箇所
- domain model/schemaは据置、純粋Editと計画を追加。
- HTTPは既存auth/Origin/Host/body予算を通るworkspace-operations入口。
- 実fixtureで91domain/server unique、外部browser10件・committed17smoke。詳細はtest-result.md。

## リスク / 確認したい点
Linux実fixtureのbackend受入。Vueの複数ペイン同時表示・3OS実機・formal軽量比較・拡張/desktop全体は親workで未完了。人間レビュー未実施。途中push/PRは行わずローカル履歴を維持する。
