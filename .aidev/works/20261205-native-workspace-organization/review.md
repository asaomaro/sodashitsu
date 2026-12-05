# レビュー — 作業場所の整理

## 上流文書点検

- requirements R1: fresh Terra medium、requirements.mdのみ内部一貫性。CHECK: ok / FINDINGS: 0。

- design R1: fresh Terra medium、designのみ内部一貫性。CHECK: findings / FINDINGS: 2。
  - [must] 成功応答はstatus/result/target_idだけだが「応答のIDと種類を依頼内容に照合」とあり操作種別が曖昧。wire定義と照合を揃える。`design.md:53` [conv:-]
  - [should] 根拠にfile:lineのみでsymbolなしと指摘。`design.md:21–25` [conv:-]
  - root判断: SHOULDは不採用。skill/protocolは`file:line`またはsymbolを根拠として許容し、既存本文に行番号の根拠がある。追加symbolを必須とする規約はない。MUSTは明確化する。

- design R2: 受理した成功応答op/UUID照合の明確化だけを独立再点検。CHECK: ok / FINDINGS: 0。design coverage11/11。

- tasks R1: fresh Terra medium、tasks.mdのみ内部一貫性。CHECK: ok / FINDINGS: 0。coverage11/11、3tasks/対象3、依存T1→T2→T3。

## タスク点検ログ

未実施。

- T1 R1: fresh Terra medium、共有domain/protocol/HTTP/ownerの正確性・規約適合。CHECK: findings / FINDINGS: 1。
  - [should] create_groupはversion nibbleだけ確認するのでnon-RFC variantの`00000000-0000-4000-0000-000000000001`をUUIDv4として受け入れる。variantも確認する。`crates/domain/src/workspace_organization.rs:101` [conv:-]
  - root: actual regression REDを追加してから新規group生成だけを修正する。実行中のT1 gateのsourceは変えず終了を待つ。

- T1 R2: R1のUUID variant修正と、実失敗を記録してから直したlogout/save待ち合わせfixtureの差分・影響を独立再点検。CHECK: ok / FINDINGS: 0。rootの修正後domain3/失効ケース1が成功。T1 unique9、fmt check成功、receipt workspace-organization-t1-fixes-green-v1 exit0/290.802秒。

## 最終独立レビュー

未実施。
