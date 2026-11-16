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
