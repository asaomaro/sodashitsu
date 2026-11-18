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
