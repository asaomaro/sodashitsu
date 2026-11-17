# 点検記録

## Tasks R1: work_inspection_core_tasks_doccheck
CHECK: ok
FINDINGS: 0
scope/依存/AC入力/アンカー/重要taskcheckの内部整合を確認。coverage strict gaps0。

## T1実装時の一次確認
- 初回compileはtest内JSONのmutable/immutable borrow重複で失敗、test cloneを先に取得して修正。負対照に加算しない。
- 通常testで`!!str` field nameを拒否するというtestの仮定が失敗。rootがdownload済serde-saphyr2.1.1の`src/de/options.rs:403-456`を直読し、reject_tagged_field_namesは標準string tagを許容する仕様と確認。外部/独自tag拒否、inertな明示string型許可という既定Optionsの意味をtestへ反映。本文/外部読込は実行しない。これはtest仮定修正であり製品guardの退行修正ではない。
- frontmatter終端以後のMarkdown内`---`を追加YAML documentと誤認するtest仮定も修正。parser Optionsの複数document拒否は直接検査し、終端後の本文はinert dataとして受理する。

## タスク点検ログ
- T1 R1 / work_inspection_core_t1_taskcheck: CHECK findings / FINDINGS 1、should1。catalogue_id=workspace_idを拒否するguardが無い（conv:-）。修正前のcompiled/named failureをt1-uuid-before.logに保持。guard追加後の通常13件pass、guardだけを外した再build/named failureとexact SHA復元をt1-uuid-negative.logに保持。T1のlogical negativesは8+1=9。
- T1 R2: CHECK ok / FINDINGS 0。taskの独立再点検を通過。
- T2 R1 / work_inspection_core_t2_taskcheck: CHECK findings / FINDINGS 1、should1。単純なdirectory名DFSではa/zがa-bより先になり、quota時の採用候補も辞書順と食い違う（conv:-）。保持上限に達する実fixtureでcompiled failureをt2-order-before.logに保持。directory prefixにslashを含めて比較し、下降/採用の前からfull relative path順にする。guard-only再build/named FAILED/exact SHA復元はt2-order-negative.log。通常33件pass。
- T2 R2: CHECK ok / FINDINGS 0。並びの規則全体とtask差分の再点検を通過。
- T3 R1 / work_inspection_core_t3_taskcheck: CHECK ok / FINDINGS 0。selected body/resource/currentness/guard/関連test差分を独立点検。
