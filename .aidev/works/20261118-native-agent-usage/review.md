# レビュー記録 — ペインの利用状況

## 上流文書の点検

requirements R1で子記録と親会話の境界を明示する指摘があり、現在の親に属する物理的な子記録に限定しR2を通過した。design R1でCodexの総数が無い行の扱いを明記する指摘があり、有効行を採用し、総数がない候補は除くと定めてR2を通過した。architectureとtasksは指摘0件だった。

## タスク点検ログ

### T1 R1

CHECK: ok
FINDINGS: 0

両記録の数値の出所、有限な行・応答ID・JSON、主と子、数値とモデルの扱い、応答へ出す項目を確認した。

### T2 R1

CHECK: ok
FINDINGS: 0

物理パス、通常ファイルとリンク、実同一FD・変更時の失敗、日付と会話ID、探索と読取りの総量を確認した。

### T3 R1

CHECK: findings
FINDINGS: 1
- [must] 別サーバーの有効なBindingScopeを渡すと、この所有者のSourcesを読める。 — 根拠: runtime/agent_usage.rs [conv:-]

BindingScopeを発行したContextが利用状況の所有者と同じことを照合し、別の実サーバーの有効なscopeを拒否する試験を追加した。

### T3 R2

CHECK: ok
FINDINGS: 0

同じサーバーが発行した実資格だけを使用し、I/O所有と配信前の再検査を行うことを確認した。

### T4 R1

CHECK: ok
FINDINGS: 0

専用HOMEの二つの記録、実PTYと報告、応答の非公開、再起動、既存起動入口、ブリッジと負対照を独立確認した。

### cross R1

CHECK: ok
FINDINGS: 0

物理記録、数値の制限、現行報告とContext、採用前の再検査、終了と実起動を工程横断で確認した。

## 最終独立レビュー R1

REVIEW: changes
FINDINGS: 3

- [must] 記録の根を正規化してから開くと、リンクを拒否する前にリンク先を開く。 — 根拠: `source.rs`・`persist/file/directory.rs` [conv:-]
- [should] サイズ超過または終端のない空白行が検査より先に除外される。 — 根拠: `agent-usage/src/lib.rs` [conv:-]
- [should] 実HTTPでI/O中の切断・認証失効・期限と実worker回収を直接観測する試験がない。 — 根拠: `panes/tests/agent_reports.rs` [conv:-]

### T5 R1

CHECK: ok
FINDINGS: 0

起点から全パス要素を非追従で開き、派生ディレクトリにも同じ再確認を適用した。行長・改行の検査後に空白行を除外する。独立点検で実HTTPの切断、失効、期限とworkerが退場して全枠が戻る観測を確認した。

### cross R2

CHECK: ok
FINDINGS: 0

開く時点のリンク境界、記録の選択とpartial、通常HTTPの資格、実workerの所有と回収が一貫することを確認した。

## 最終独立レビュー R2

REVIEW: approve
FINDINGS: 0

製品 `38b6a58` でR1の3件を解消した。起点と途中のリンク、空白行の長さと終端、切断・ログアウト・期限時の実際のworker終了と全枠回収を確認した。受け入れ基準5件、Rust824件と実起動2本、負対照の生ログと記録のSHA-256を照合した。
