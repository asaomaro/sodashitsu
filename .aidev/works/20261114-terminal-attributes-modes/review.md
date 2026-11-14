# レビュー記録: attributes/modes

## 上流文書
requirements/design/architecture/tasksは各R1 CHECK ok/FINDINGS0。rootがprimary source/実crate/oracleを照合、別contextは内部一貫性のみ。

## タスク点検ログ
T1はfixture/文書としてcross/finalへ集約。元47caseを不変で残すv2fixture85caseを追加、全byte再生成と試作43fileの再生成一致。

T2 R1 CHECK ok/FINDINGS0（codec_taskcheck）。13terminal tests通過、generic default dispatch/色引数消費/hook true抑制/soft reset opt-inを確認。rootがansi.rs以外の2library source/manifest/license/README全byte一致を照合。
