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

### cross R1

CHECK: ok
FINDINGS: 0

現行資格と設定、物理PJと実Gitの読み取り、終了と再照合、制限と素のHTTP、実起動・負対照を横断して確認した。


## 最終独立レビュー R1

REVIEW: changes
FINDINGS: 2
- [must] 小さい出力でも追跡ファイルが大きいと実Gitの使用メモリが増え、既存の出力上限と期限だけでは負荷を制限できない。 — 根拠: runtime/git_history/process.rs [conv:-]
- [should] 親リポジトリでステージしたgitlinkの追加・変更・削除が一覧と差分から消える。 — 根拠: runtime/git_history/worktree.rs [conv:-]

Git子のアドレス空間とCPU時間を制限する。親が保持するgitlinkの変更は一覧・短い差分に含め、サブモジュール配下の作業内容は比較から外す。

### T5 R1

CHECK: ok
FINDINGS: 0

子だけのOS資源制限と既存制限、サブモジュール参照のステージ済み表示、保護と負対照を確認した。

### cross R2

CHECK: ok
FINDINGS: 0

物理作業ツリーと子の資源制限が実HTTPの経路で効き、gitlinkの一覧と短い差分、エラーと枠、停止と実起動が揃うことを確認した。

## 最終独立レビュー R2

REVIEW: approve
FINDINGS: 0

製品 `011cefb` で64MiBの追跡済み比較が定形エラーになり、直後の通常パッチは取得できた。実際に初期化したサブモジュールを持つ部分PJで、サブモジュール内部の未コミット編集は表示されず、checkoutした参照変更とステージ後の参照変更はそれぞれ一覧と短い差分に出た。Rust851件、実起動2本、旧実装の負対照を照合した。
