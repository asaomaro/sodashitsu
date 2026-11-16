# 検証記録（作業中）

## T1 開発中の検証
typed ManagedIdは現在registrationの共通identifier規則を使い、無効idをIO前に拒否する。enableはbinding/対象/root/file inventory/hashを全検証し、変更保存のcommit内と既にenabledのno-opでも再確認する。disableはbinding不一致やpayload破損でもenabledだけをfalseへ更新でき、removeは現在bindingが対応する登録だけを外してcode/dataを保持する。

新integration5件でidentifier境界、Rust/Node×user/project管理、no-op bytes/mode保持、破損停止/削除とdata保持、manual編集/通常未管理/欠落の保護を確認。private unit4件で変更/no-op有効化の再検査、caller drop、commit中取消/期限/lease/effect、独立Store間競合を確認した。

4負対照は他build/点検を停止し、一箇所ずつ変更→実cargo再buildで指定test FAILED→finallyでbytes exact復元を確認した。raw `t1-negative-*.txt`、store.rs復元SHA256 `f61705b3f99fc280a730c64bde15280c6a499882fb59377bd98f360623a7cf5a`。

|保護|対象test|
|---|---|
|remove時の現在binding|manually_changed_managed_registration_can_be_disabled_but_not_enabled_or_removed|
|disableのpayload非依存|broken_payload_does_not_prevent_explicit_disable_or_registration_removal|
|no-op enableの再検査|management_enable_rechecks_payload_for_changed_and_noop_current_documents|
|commit enableの再検査|同上|

CLI管理操作・実server adapter・実grant結合/全体smokeはまだ未受入。

復元後、package全59件＋host registration14/PackageRef4の77 uniqueが通過。all-target/all-features clippyとfmtも通過。T1 taskcheck R1は指摘0。新規core APIから承認台帳へ書く経路はなく、project有効化は現在の画面承認を代行しない。
