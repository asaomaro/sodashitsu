# 独立点検

## tasks R1
委譲先package_install_child_tasks_check。CHECK: ok / FINDINGS: 0。CLI report済み。

## タスク点検ログ
- T1 R1 / package_install_metadata_taskcheck: [should] with_enabledがEntryのcanonical byte限界を再検証せず、true→falseの1byte増加で不正Entryを返し得る。Result<Self>でfinishを通す形へ修正し、exact FILE_BYTESの回帰/負対照を追加する。根拠: registration/package.rs::with_enabled [conv:-]
- T1 R2 / 同context修正再点検: CHECK: ok / FINDINGS: 0。CLI report済み。54 unique scoped検証と5負対照を記録。
- T2 R1 / package_install_artifact_taskcheck: CHECK: ok / FINDINGS: 0。CLI report済み。41 scoped検証と4負対照、all-features clippy/fmt/no-default check通過。
- T3 R1 / package_install_store_taskcheck: [should] 初回snapshotで既存.sodaを観測していても、後で移動された.sodaをscope_createdだけで自己初期化として採用し得る。snapshotへ安定読取時のscope directory存在を公開し、既存ならConflictとして拒否。修正前の再現test FAILEDを記録。根拠: managed/store.rsのscope_created [conv:-]
- T3 R2 / 同context修正再点検: CHECK: ok / FINDINGS: 0。CLI report済み。全package47件＋回帰1件、修正影響の再実行と6負対照を記録。
- T4 R1 / package_install_cli_taskcheck: CHECK: ok / FINDINGS: 0。CLI report済み。46 unique scoped検証と3負対照。後続の恒久smoke拡張はtest-onlyでcross/finalへ含める。
- cross R1 / package_install_producer_cross: CHECK: ok / FINDINGS: 0。T1–T4の値/budget/source CAS/IO所有/trace/CLI/DTOと恒久smokeの接続を点検、CLI report済み。

## 正式review R1
委譲先package_install_producer_final（実装セッションとは別のcontext）。CHECK: findings / FINDINGS: 1。
- [should] 初回projectで自己作成した.sodaを採用する際、元rootのidentity/uid/mode変更も採用し得る。SourceVersionが扱うroot metadataを保持/比較し、自分が作った子追加だけを許容する。根拠: managed/store.rsのscope_created分岐、store/edit.rs::version [conv:-]

taskcheckの既修正2件は正式review件数に混ぜない。正式指摘を記録してからcodingへ差し戻す。T3 taskcheckの2roundは使い切っておりリセットしない。修正差分をcross R2と正式review R2で再点検する。

## 修正cross R2
package_install_producer_crossによるSnapshot→自己初期化→CASの修正差分点検はCHECK: ok / FINDINGS: 0。CLI report済み。

## 正式review R2
package_install_producer_finalがe186548..9518262の修正差分とR1解消を独立再点検し、CHECK: ok / FINDINGS: 0。R1のshouldは解消済み。正式通算はmust0/should1/nit0（taskcheck2件は含めない）。175 unique scopedと修正committed外部smoke GO、未結合はtest-resultの穴へ明記。子reviewを承認し、兄弟02へ自律継続する。人間レビュー未実施、途中push/PRなし。
