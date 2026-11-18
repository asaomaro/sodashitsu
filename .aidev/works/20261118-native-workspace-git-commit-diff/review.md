# 独立した工程点検

## 要件 R1

CHECK: ok
FINDINGS: 0

完全なコミットID、現行PJ、単一ファイル、第一親と対象範囲を確認した。

## 設計 R1

CHECK: ok
FINDINGS: 0

完全IDと単一ファイルの照会、ルート・第一親、既存の実行境界と上限を照合した。

## 構造設計 R1

CHECK: ok
FINDINGS: 0

同じ所有者と期限で型照会から差分へ進むこと、物理FDと現在性、公開する範囲を確認した。

## 作業計画 R1

CHECK: ok
FINDINGS: 0

5つのタスクと受け入れ基準の対応、依存と実際の検証方法を確認した。

### T1 R1

CHECK: ok
FINDINGS: 0

完全ID、既存FilePath、厳密JSONとGitの型、制御文字と出力上限を確認した。

### T2 R1

CHECK: findings
FINDINGS: 1
- [must] 通常のgitlinkは参照先オブジェクトを持たないことがあり、cat-fileのmissingでは単一ファイルと区別できない。 — 根拠: runtime/git_history/diff.rs [conv:-]

コミットと第一親のls-treeのモードを確認するようにし、参照先オブジェクトのない実gitlinkを試験する。

### T2 R2

CHECK: ok
FINDINGS: 0

参照先objectのないgitlinkと、第一親にだけあるgitlinkを実リポジトリで区別できることを確認した。

### T3 R1

CHECK: ok
FINDINGS: 0

履歴と差分が同じ実Caller、物理PJと設定世代、期限、枠、実回収を使うことを確認した。

### T4 R1

CHECK: ok
FINDINGS: 0

通常認証、本文上限、現在のPJ、既存ファイル経路とブリッジ拒否を確認した。

### T5 R1

CHECK: ok
FINDINGS: 0

実起動、拒否経路、履歴の既存起動、負対照と利用手順を確認した。
