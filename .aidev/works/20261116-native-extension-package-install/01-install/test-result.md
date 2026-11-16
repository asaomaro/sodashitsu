# 検証記録（作業中）

## T1 開発中の検証
package既存14件＋header新規2件は通過。host registration-only/no-default featureのcheck通過。初回controller試験は新テストの期待stateをFailedとして失敗した。既存Controller::start_one→Status::exitedは準備失敗をBackoffにするため、製品挙動は変更せず期待値を訂正する。実child無しのassertを維持する。

生出力:
```text
---- managed_start_reload_restart_rejects_resolver_without_verification stdout ----

thread 'managed_start_reload_restart_rejects_resolver_without_verification' (757926) panicked at crates/extension-host/tests/controller_runtime.rs:59:5:
assertion `left == right` failed
  left: Backoff
 right: Failed
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

failures:
    managed_start_reload_restart_rejects_resolver_without_verification

test result: FAILED. 19 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10.08s

error: test failed, to rerun pass `-p sodashitsu-extension-host --test controller_runtime`
```

同テストのrestartはstart/reloadと違って準備失敗を直接返す。成功専用helperへ渡していたテストを、Busyのみ待ち、PackageUnverifiedを直接assertする形に訂正した。製品側は変更なし。失敗生出力は`t1-initial-restart-expectation.txt`。訂正後の単独controller/registration17件は通過。

## T1 負対照
他のbuild/点検を止め、一箇所ずつ変更→実cargo再build/test→finallyでexact bytes復元。4件ともコンパイルエラーではなく指定testのFAILEDを確認した。生出力は`t1-negative-*.txt`。

|保護|対象test|復元SHA256|
|---|---|---|
|参照の値/version検証|package_reference_rejects_unknown_fields_versions_and_noncanonical_ids_or_hashes|0c918447325426e11a3da05581e1c5834e3142e056d52037ef1c504a9bf9bf2c|
|enabled正規化|binding_ignores_enabled_and_package_reference_but_covers_current_registration|4d0fccba1352dd449692690c876b20c1ae7a702c535ae02fcf08f0425f478204|
|header単独のcontainer合計上限|header_alone_rejects_invalid_associations_truncation_and_aggregate_limits|28d3b4ad16020165f625caee8708c26ccdde1f28ce3bdb2e0b1413a27e250ce1|
|実prepareからの検証接点|managed_start_reload_restart_rejects_resolver_without_verification|851300116ca275d97c6d623d21d984d5c4ed1a92cf82c7b7756401bbd9c1318c|

headerの元bytes保持・strict参照・通常Entry・新bindingは現行機能で、旧reader/変換は追加していない。serverの実package verifier、導入管理と親の全AC受入はまだ未完了。

T1 R1の指摘修正ではwith_enabledをResult化しfinishを通す。実際にcanonical EntryをFILE_BYTESちょうどに組み、falseの1byte増加をLimitとして拒否する回帰testを追加。検証を外して旧実装相当の無検査EntryをOkで返す負対照で指定testのFAILEDを確認し、bytes exact復元→再build後4件通過。生出力`t1-negative-enabled-limit.txt`、修正後package.rs SHA256 `44d7bdfdb6c021598eda837bc3bcb0013e221f6180e3987210a7861bc25aa1da`。

修正前に通過したscoped53件に新規境界1件を追加し、T1の検証対象は54 unique。修正はwith_enabledとその呼出テストに限定し、影響するregistration_package4件を再実行した。clippy全target/features、fmt、registration-only/no-default checkも通過。他OS実機/正式性能は未検証。

## T2 開発中の検証
準備fileのNOFOLLOW/create-only/600・700/8MiB、最大1024entryと独立directory stream、非UTF8/link/FIFOのliteral一覧を実IOで確認。private gatesでforeign target/parent置換、caller drop中の実FDとpool slot、取消後の完了artifact残存を確認する。同Contextのuser/project登録、scope/CAS/final predicate・read無副作用を確認する。準備artifactの残存はpublic登録effect noneと両立する。

初回compileではnix dir feature不足、cancel testではOutcome::CancelledをSettlementと誤認した型エラーを検知し訂正。詳細はdecisions D2。途中のhost commandにstore::edit filterがintegration testにも適用され0件となった出力は成功件数に数えず、filterなしでconfig_edit/config_in_contextを実行する。

4負対照は他build/点検停止中に1箇所ずつ実rebuildし、各指定testのFAILEDを確認した。生出力`t2-negative-*.txt`。全てfinallyでbytes exact復元した。

|保護|対象test|復元SHA256|
|---|---|---|
|artifact create-only|artifacts_never_overwrite_existing_files_links_or_special_entries|03438868cb8706e936bebdeb29c4f78e95d2085f5e4885fc153b0f761ce612a2|
|cleanupのidentity|foreign_target_after_open_is_preserved_and_cleanup_is_incomplete|同上|
|directory上限|bounded_directory_names_are_complete_independent_and_do_not_follow_entries|同上|
|同Context final predicate|final_predicate_failure_preserves_registration_and_completed_artifacts|d6400cab861a664dd59403b1ebe6aa27df0f723131768d1f603b9611b70bfd57|

復元後のT2 scopedは41 unique通過（artifact unit4/integration5、既存atomic9/files9、config_in_context4/config_edit8/store edit unit2）。0件filter出力は含めない。all-target/all-feature clippy、fmt、persist no-default checkも通過。独立taskcheck R1は指摘0。親の実server/現在grantや正式OS・性能の検証は含まない。
