# 検証記録

## T1
native trust11試験とDoc compile-fail3試験（登録2+trust1）成功。t1-trust-tests.txt/t1-doc-tests.txt。scope/root/全field/hash、default/許可順、同digestDeny/時計逆行、非変異lookupとdecision置換後のprevious非権限、revoke2種、u64MAX、strict必須field/shape/snapshot整合、256上限で非間引き/元値保持、input/depth/node/canonical膨張を確認。

固定SHA256 vectorはPython標準hashlibでdomain/scope/root長framingと手製native Entry canonical値から独立計算し、Rust試験へ固定。旧Node/原典oracleではない。全consumer compiler/host clippy -D warnings成功。新規pure coreの通常検証で失敗なし。旧Store/controllerへの結線は次work。

## T2
全consumer compiler/host clippy -D warnings/fmtとtrust-only production release起動成功（t2-*.txt）。root auditで旧型/reader/旧hash/日付/launchへの依存なし。旧consumer直接切替は次workとして資料と親進捗を同期。
