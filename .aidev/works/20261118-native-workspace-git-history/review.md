# 独立した工程点検

## 要件 R1

CHECK: ok
FINDINGS: 0

対象ワークスペースと現行のGit履歴、外部操作を避けること、受け入れの条件を確認した。

## 設計 R1

CHECK: findings
FINDINGS: 1
- [should] 部分PJの基準となる作業ツリーのルートを明示する。 — 根拠: design.md:8–9 [conv:-]

相対pathspecは選んだ.gitを含む作業ツリーのルートを基準にする。

## 設計 R2

CHECK: ok
FINDINGS: 0

実リポジトリと作業ツリーの基準、部分PJのpathspecを再確認した。

## 構造設計 R1

CHECK: ok
FINDINGS: 0

履歴の形式、実体の検査、プロセスの回収とHTTPの境界を確認した。

## 作業計画 R1

CHECK: ok
FINDINGS: 0

各タスクの依存、受け入れ基準と実プロセスの観測条件を確認した。

## タスク点検ログ

### T1 R1

CHECK: ok
FINDINGS: 0

4欄、完全なGit ID、応答と表示を検証した。

### T2 R1

CHECK: ok
FINDINGS: 0

実プロジェクトと最寄りの.git、FDに固定したcwd、Gitの固定引数と環境、出力を読み切る前の停止とプロセスの回収を照合した。

### T3 R1

CHECK: ok
FINDINGS: 0

実Caller、PJ世代の採用時再照合、専用枠の保持、絶対期限と実回収を点検した。

### T4 R1

CHECK: ok
FINDINGS: 0

認証済みHTTP、1KiB、現在PJ、ブリッジ資格の境界と既存のファイル入口を確認した。

### T5 R1

CHECK: findings
FINDINGS: 1
- [should] 起動確認が途中で失敗しても、サーバーとその別グループのGitを通常停止で回収する。 — 根拠: scripts/smoke_git_history.py [conv:-]

試験が失敗した場合も通常停止を先に要求し、未回収の場合だけ強制停止する。検証用の子自身も有限時間で終了する。

### T5 R2

CHECK: ok
FINDINGS: 0

失敗時にも通常停止を試すことと、時間で終了する検証用プロセスを確認した。

### cross R1

CHECK: ok
FINDINGS: 0

HTTPと実Caller、PJの設定・物理Git、実プロセスの実行・上限・回収、配布用の検証の間で条件が維持されることを確認した。

## 最終独立レビュー R1

CHECK: findings
FINDINGS: 3
- [must] `git clone --shared` の代替オブジェクト先から別の物理リポジトリを参照できる。 — 根拠: runtime/git_history/repository.rs [conv:-]
- [should] リポジトリ直下の「.」pathspecで空コミットと枝の先端が欠落する。 — 根拠: runtime/git_history/process.rs [conv:-]
- [should] `log.excludeDecoration` が枝名を消せる。 — 根拠: runtime/git_history/process.rs [conv:-]

隔離Gitで3件を再現した。ローカル実体に制限する子プロセスを使い、直下のpathspecと参照の指定を修正する。

### T6 R1

CHECK: ok
FINDINGS: 0

子にだけ掛かるファイル制限、別ストレージの拒否、root履歴、参照名の設定と実回収を確認した。

### cross R2

CHECK: findings
FINDINGS: 1
- [should] システムライブラリは必要なファイル単位で許可し、同じディレクトリ内の別のメタデータを開けないようにする。 — 根拠: runtime/git_history/process/confinement.rs [conv:-]

実行ファイルが必要とするライブラリを信頼済みシステムローダーで取得し、ファイル単位で許可する。

### T7 R1

CHECK: ok
FINDINGS: 0

標準ローダーから依存一覧を得る子の所有、個々の通常ファイルの許可、実ファイルから隣接データが読めないことを確認した。横断点検は規定の2巡を完了したため、残件の解消は最終R2でも照合する。

## 最終独立レビュー R2

CHECK: ok
FINDINGS: 0

空コミット、枝とタグ、共有オブジェクトの拒否、子のファイル制限と個々のライブラリ許可、実プロセス回収を再確認した。配布用のログと負対照6件、ソースの復元情報のハッシュが一致した。
