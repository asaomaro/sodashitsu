# 点検記録

## 最終review R1: work_inspection_core_fresh_final
CHECK: findings
FINDINGS: 1
- [should] 明示設定した規約root自体の不存在も保持する。初期CODEX_HOME/CLAUDE_CONFIG_DIRが存在しない場合、後からdirectory/規約を作っても既存skill readがchangedにならない。 — 根拠: crates/work-inspection/src/sources.rs::configured [conv:-]
実際のCore差分を新規contextで要件/価値/正確性/規約/保守性から点検。crossの空規約/容量修正を含めて確認し、上記をcodingへ差し戻す。actual auth/HTTP/UIは子scope外として引き継ぐ。

R1修正: trusted startup configured rootのNotFoundを非DeserializeのAbsentRootとしてpath課金保持し、既存readの前後で未作成を再検査。出現時はChangedへ。HOME/engine/adminは固定最大3 distinct paths、各4096byte以下、<=17 boundary/PJと合わせた必須保持は128KiB未満であり、source採用前に課金する。Codex/Claude両方の実FS compiled failureをreview-missing-root-before.logに保持、保持guardだけのrebuild/named FAILED/exact SHA復元はreview-missing-root-negative.log。復元後46 unit+1doc pass。

## 最終review R2: work_inspection_core_fresh_final
CHECK: ok
FINDINGS: 0
R1の解消と31aab→94d33の修正差分のmust/shouldを独立再点検。external94d33/63 unique smokeも通過。最終review通算must0/should1/nit0、全解消（taskcheck/cross指摘を混ぜない）。Core sliceは承認し、actual auth/HTTP/Vueは後続へ残す。walkthroughは差分が大きくFS/metadata/contractの責務を跨ぐため作成する。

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
- cross R1 / work_inspection_core_cross: CHECK findings / FINDINGS 1、should1。規約が全て空/不存在だと優先判定probeがItemに付かず、後の規約追加でも既存skillを読める（conv:-）。cross-rule-before.logに実compiled/named失敗を保持。catalogue自身にも未採用の空/不存在probeを課金保持し、selected ruleのprobeと同じverify helperへ接続。不存在parentもno-follow/anchor再検査付きmetadata観測で扱う。Codex/Claude・空規約・user root後出現の5実FSケースを確認。保持guardだけを外したcompiled/named failureとexact SHA復元はcross-rule-negative.log。通常44+doc1 pass。
- cross R2: CHECK findings / FINDINGS 1、should1。R1修正でroot採用後にprobe容量不足をhard Limitにしてpartial契約から外した点（conv:-）。cross-quota-before.logで長いprivate祖先rootの実compiled failureを保持。source採用前に固定rule snapshotの最大量を予約、各source処理後に未使用分を返却して最終課金へ戻す。採用済guardを落とさずpartialとなり、root文字列の実保持量より過小課金しない。予約guardのみ外したcompiled/named FAILED/exact SHA復元はcross-quota-negative.log。全45+doc1 pass。crossは2巡上限のためD6どおりfresh finalで全体と修正を確認する（0件へ上書き/resetしない）。
