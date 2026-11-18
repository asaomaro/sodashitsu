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

## タスク点検ログ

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

### cross R1

CHECK: ok
FINDINGS: 0

通常資格と物理PJ、共通実行枠と停止、完全IDと対象ファイル、実HTTPと配布用の検証経路を横断して照合した。


## 最終独立レビュー R1

REVIEW: changes
FINDINGS: 2
- [must] 浅いcloneは実際の第一親を持つコミットをルートとして返し、graftsは異なる第一親との差分を返す。 — 根拠: runtime/git_history/diff.rs [conv:-]
- [should] ローカルのignoreSubmodulesでコミットに記録されたgitlinkの変更が全体パッチから消える。 — 根拠: runtime/git_history/diff.rs、docs/workspace-git.md [conv:-]

差分のGitに記録された親を使わせ、必要な親が読み出せない場合は定形エラーとする。プロジェクト全体はコミット内のgitlinkを短い形式で表示する。単一ファイルの扱いと作業ツリーは既存の契約を維持する。

### T6 R1

CHECK: ok
FINDINGS: 0

実親の固定環境、単一パスでも必要な親を読み取れない場合の拒否、gitlinkの全体表示、既存枠を照合した。

### cross R2

CHECK: ok
FINDINGS: 0

記録された親を使う設定が型と差分の両方に効き、範囲、定形エラー、認証と子の実行枠に漏れがないことを照合した。

## 最終独立レビュー R2

REVIEW: approve
FINDINGS: 0

コミットに記録された第一親、欠損時の定形エラー、gitlinkの全体表示、単一パスの扱いを差分と実Git試験で照合した。修正前の3件の失敗と、修正後 `3571a77` のRust799件・実起動2本、証跡のハッシュを確認した。
