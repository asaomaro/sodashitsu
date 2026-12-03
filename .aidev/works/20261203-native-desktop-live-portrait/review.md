# レビュー記録: 連動立ち絵

## タスク点検ログ

### T1 R1 — 独立Terra medium

CHECK: findings
FINDINGS: 1

- [must][conv:-] `conversation/status.rs:37` Updateが正常GETのUnknown/Changedと、RPC errorのUnknown/Changedを区別しないため、GTKへ正常GETで会話を開ける能力の有無を渡せない。 / 対応: 正常GETの確認を接続世代と一緒に伝え、接続/認証/観測errorで解除する。修正と同じ試験による旧実装のassertion失敗を行ってから受け入れる。

### T1 R2 — 独立Terra medium

CHECK: ok
FINDINGS: 0

正常GETの確認をget_succeededに含め、接続/認証/観測エラーではfalseに戻す修正を点検。R1のproducer型の不足は解消。rootは57件成功、実v1のproduct prefixと同一の新testのassertion失敗、元のsourceと保存済み正例library全53件の再成功、fmtとdiff検査を確認した。T1受入。通常配布物/GTKの受入はT2/T3へ残す。
