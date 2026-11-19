# レビュー記録 — 引き受けた起動依頼を実行する

requirements、design、architecture、tasksをそれぞれ独立点検し、指摘は0件だった。現在の起動依頼の資格と実行結果の区別、保存と子の所有、上位計画への接続を確認した。

### T1 R1

CHECK: ok
FINDINGS: 0

厳密な起動操作、手動の結果報告と実起動の分離、結果・引受値の応答制限、固定実行名と作業ディレクトリのFDを確認した。

### T2

CHECK: ok
FINDINGS: 0

引受と実接続の一致、枠の取得と回収、物理プロジェクトの照合、期限と終了、単一の結果の所有を確認した。

### T3 R1

CHECK: findings
FINDINGS: 1

- [should] 通常ペインと同じ `TERM=xterm-256color` を渡す。 — 根拠: `panes/operator_jobs.rs` と `panes/hub.rs` [conv:-]

### T3 R2

CHECK: ok
FINDINGS: 0

通常起動と依頼からの起動が同じPTY用の環境を使用すること、実PTYの確認で `TERM` も記録することを確認した。

### T4

CHECK: ok
FINDINGS: 0

起動の実バイナリ、既存の依頼確認、公開API、PTYの環境と終了を独立点検した。

### cross R1

CHECK: findings
FINDINGS: 1

- [must] 最終の物理照合からHubでの確定・OS起動までにパスを差し替えると、保持した旧ディレクトリのFDで起動できる。実起動直前の照合とその間の差し替え試験を追加する。 — 根拠: `panes/operator_jobs.rs` と `panes/owner.rs` [conv:-]

### T5

CHECK: ok
FINDINGS: 0

保持したディレクトリと現在のプロジェクトをOSの起動を行うブロックで照合する。起動確定後にパスを差し替えた試験で、以前と新しいプロジェクト双方の未起動を確認した。
