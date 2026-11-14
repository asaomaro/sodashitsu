# レビュー記録: attributes/modes

## 上流文書
requirements/design/architecture/tasksは各R1 CHECK ok/FINDINGS0。rootがprimary source/実crate/oracleを照合、別contextは内部一貫性のみ。

## タスク点検ログ
T1はfixture/文書としてcross/finalへ集約。元47caseを不変で残すv2fixture85caseを追加、全byte再生成と試作43fileの再生成一致。

T2 R1 CHECK ok/FINDINGS0（codec_taskcheck）。13terminal tests通過、generic default dispatch/色引数消費/hook true抑制/soft reset opt-inを確認。rootがansi.rs以外の2library source/manifest/license/README全byte一致を照合。

T3 R1 CHECK ok/FINDINGS0（cli_taskcheck）。その後rootの追加primary照合で、前行末のerase/overwrite後にprev-cell WRAPLINEが失われ、3caseで原典と異なる問題を検出。negative-wrap-row-before.txtの実production kernel testが失敗したため、設計へ戻して独立した行wrap状態/明示spaceの保持を追加する。T3は未完了で、agent R1の0を完成扱いしない。

```text
   Compiling sodashitsu-terminal v0.1.0 (/workspaces/sodashiitsu-rust/crates/terminal)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.66s
     Running tests/kernel_compat.rs (target/debug/build/sodashitsu-terminal/31eaea8280eabf91/out/kernel_compat-31eaea8280eabf91)

running 1 test
test reverse_wrap_survives_previous_row_edits ... FAILED

failures:

---- reverse_wrap_survives_previous_row_edits stdout ----

thread 'reverse_wrap_survives_previous_row_edits' (2693155) panicked at crates/terminal/tests/kernel_compat.rs:199:9:
assertion `left == right` failed: "edge-erase-wrapped-end"
  left: (1, 1)
 right: (7, 0)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    reverse_wrap_survives_previous_row_edits

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.07s

error: test failed, to rerun pass `-p sodashitsu-terminal --test kernel_compat`
```

Design R2: should1（Row true設定のopt-in条件を明記）、nit1（grid/row.rsを対象へ追加）をCLI記録してから修正。start時のsize差警告は委譲前の自己校正（AC3旧件数/表現修正）によるもので、R2指摘の修正を先に行ってはいない。doccheck上限2に達したため追加roundを作らず、修正済み内容と不変条件の最終確認を60reviewへ渡す。

T3再実装検証: terminal20件成功・clippy警告なし。row-marker/explicit-space/C0-routeの3負対照は対象runtime assertionで失敗しexact hash復旧。optional serdeのfalse省略/legacy decode/metadata Eqも成功（t3-serde.txt）。Row40bytesに対するupstream固定32byte swapを安全なVec::swapへ置換。91case原典全byte再採取一致、旧47case object不変。R2独立点検へ渡した。

T3 R2: CHECK ok / FINDINGS 0。Row独立metadata/C0 routing/safe swapを含む再実装全体を独立点検し受入。

T4 R1: should1 / 内部WIDE_CHAR_SPACERがEXPLICIT_SPACEを引き継ぎwide上書き後reverse BSが誤る。CLIへ記録後、原典92case再採取で期待cursor(7,0)をroot確認。leading/trailing両内部placeholderを除外し回帰テストと負対照を追加。

T4 R2: must0/should0/nit1（design AC3の旧91×2表記）。CLI記録後92×2へ修正。placeholder両経路の不変条件を再点検して機能指摘なし。round2上限のためnit修正の確認はcross/finalへ。

cross R1: nit1（tasks比較条件の86一致を87一致へ修正）、機能must/shouldなし。CLI記録後修正、最終reviewで確認する。

root要件/価値照合: 元47case不変・拡張92caseで属性4残差を実際に解消し、query5差とlive/ANSI/metadata/PTYを未完了のまま残した。型つきblink/overlineとcanonical行観測を実Sessionから提供し、UI描画や親T3全体を完成と混同していない。AC1–5のcoverage gaps0、source/依存一次照合はrootだけで実施。

## 最終独立レビュー R1
CHECK ok / FINDINGS 0、must0/should0/nit0。別contextが全work差分・要件/価値/正確性/規約/保守性を確認。上流上限後のRow条件/C0/safe swap、両wide placeholder、92/87整合も再確認。rootが一次照合、agentは内部点検のみ。レビュー補助は不要（採取・owned patch・制約文書とタスク別証跡がある）。
