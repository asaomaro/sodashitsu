# レビュー記録 — Git の変更状況と未コミット差分

## 上流文書の点検

requirements、design、architecture、tasksを別コンテキストで点検し、すべて0件だった。単一差分のパスの出力を実Gitで追加確認し、AC表記をaidevのcoverageに合わせた。

## タスク点検ログ

### T1 R1、R2

CHECK: ok
FINDINGS: 0

通常の入出力と、実Gitで追試して加えたステージ削除・同名未追跡、未追跡埋め込みリポジトリの形式を独立して確認した。

### T2 R1

CHECK: ok
FINDINGS: 0

Git cwdの実FDとメタデータの単一FD、部分の読み取り、Gitによる単一パスの確認、子制限と回収、既存Gitの権限を独立に照合した。

### T3 R1

CHECK: ok
FINDINGS: 0

同じ通常資格、設定済みの現行PJ、共通枠と期限、no-store、既存ルート、ブリッジ拒否を確認した。

### T4 R1

CHECK: ok
FINDINGS: 0

実起動、Gitの前後差分、部分PJ・競合・未追跡、ブリッジの拒否と負対照を確認した。
