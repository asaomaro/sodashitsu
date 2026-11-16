# 点検記録

## 上流点検
- requirements R1: node_sdk_requirements_doccheck別context、CHECK: ok / FINDINGS: 0。8AC/目的/scope/言語固有所有と残作業の内部一貫性を点検。

- design R1: must1/should1（report2を修正前に記録）。fault/EOFのevent保持とclosingのqueue回収が曖昧、CloseReport reason/件数snapshot対象が未定義。送信待ちqueueとevent queueの回収を分け、reasonとPending集合/時点を最小追記する。

- design R2: CHECK: ok / FINDINGS: 0。R1の2点を含む内部一貫性を再点検。上限2roundを維持し、scope/APIの再定義や第3roundは行わない。

- architecture R1: node_sdk_architecture_doccheck、CHECK: ok / FINDINGS: 0。モジュール/図/owner表、Promise移譲・callback/timer・generic closeとstdio解除の内部一貫性を点検。

- tasks R1: node_sdk_tasks_doccheck、CHECK: ok / FINDINGS: 0。5task/依存/8AC、T5の正式工程消化と点検/commit方針を独立確認。coverage strict8/8 gap0。

## タスク点検ログ
- T1 R1: node_sdk_codec_taskcheck別context、CHECK: ok / FINDINGS: 0。現在codec/framer/厳密標準JSON・値/制限/非実行hook・native producer往復を正確性/規約で点検。
- T2 R1: node_sdk_session_taskcheck別context、CHECK: ok / FINDINGS: 0。generic Sessionの要求/取消/期限・byte/slot/event上限とactual cleanup所有を正確性/規約で点検。
- T3 R1: node_sdk_stdio_taskcheck別context、CHECK: ok / FINDINGS: 0。stdio claimとgenericの分離、IO終端/期限後のowner保持、実例/型と実pipe試験を正確性/規約で点検。

## 横断点検
- cross R1: node_sdk_cross別context、CHECK: ok / FINDINGS: 0。codec→Session→stdio→型/実例→実server→恒久smoke/docsのタスク間不変条件を点検。
