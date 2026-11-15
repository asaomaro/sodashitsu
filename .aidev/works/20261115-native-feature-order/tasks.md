# タスク: 依存順と残scope

## 作業順序と依存関係
単一docs task。light/autonomous（振る舞い不変、既存3文書、共有API/schema/依存追加なし）。上流3文書はrequirementsで1回承認、taskcheck/crossなし、fresh finalは行う。

- [x] T1: 基盤/残UIと依存を3文書へ反映
  対象: 親tasks.md::T6/T7/T8/T10/T11/T12と新T13、親architecture.md::段階表、docs/migration/progress.md::N2/N3と残scope
  依存: なし
  AC: AC1, AC2, AC3
  検証: 親/本work coverage strict、元17AC不変、3文書のみ/実装tree無変更、fresh final。local commit後、committed外部worktreeのserver起動smokeを行う。

## テスト方針
runtimeコードを変えないため全testsを重複実行しない。親と本workのaidev coverage、依存の明示検査、git diff範囲を確認。実コードは9a3b93eまでで受入済み。文書のみworkの起動確認は外部--server（HTTP/CLI/WS/TLS実起動）の1項目に絞り、configを一時設定してexact復元する。全17/全browserの再成功とは数えない。
