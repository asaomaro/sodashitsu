# テスト結果: 現在パッケージの導入producer

## 正式test R1
173 unique passed / 0 failed / 0 skipped。実行commandと生出力は`t5-formal.txt`。新Snapshot情報がhost/管理Storeへ接続された最終コードをscopedで確認した。workspace全体testは実行していない。

|対象|件数|
|---|---:|
|package全tests（unit16/bundle9/io8/managed8/manifest7）|48|
|host registration14/PackageRef4/controller20/config_edit8/config_in_context4/store unit2|52|
|persist artifact unit4/integration5/既存atomic9/files9|27|
|Sodactl全scoped tests|29|
|Vue current extension/registration純粋tests|16|
|実served app.jsのmanaged登録browser test|1|

clippyはhost/package/persist/CLIのall-target/all-featuresで警告をerrorとして検査。fmt、Vue typecheckも通過。新browser testはDOM上のJSON/確認/保存結果/再読取とブラウザの送信requestを判定に使い、harnessが現在app.jsのserve bytesを確認した。

## 修正後の正式test R2
修正済みproduct commitは`951826292e7dadd5cc12acabb8c15703d0224d2a`。追加された2件を含め175 unique passed / 0 failed / 0 skipped。R2では共有Snapshotの変更が影響するpackage50/host52/Sodactl29の131件を再実行し、変更のないpersist27/Vue16/browser1の44件はR1の結果を再利用した。raw command/outputは`t5-formal-r2.txt`。host/package/persist/CLIのall-target/all-feature clippyとfmtも再通過。実行していない全workspaceやOSを受入済みにはしない。

## 受け入れ基準ごとの判定（子01の凍結scopeだけ）
- AC1: pass（producer範囲）— 実Rust/Node配布物とuser/project導入、disabled、宣言bytes/bit/target、無実行をCLI/IO/独立Pythonで確認。
- AC2: pass — missing/empty/invalid/unverifiedとread無副作用、header単独読取を確認。
- AC4: pass（producer範囲）— source CAS/manual保護、scope directory置換、実IO所有/取消/期限/commit/cleanup、配置monitorと登録effect/出力損失を確認。
- AC5: pass（core/既定拒否だけ）— full hash/inventory/bindingと未提供resolverからの開始/reload/restart拒否。実server verifierの接続/現在grant/失効を含む親AC5の全受入は未完了。
- AC6: pass（producer範囲）— 通常Entry/managed DTOと既存host/scoped CLI、実画面の往復を確認。実SDK/server結合は親へ残す。旧reader/本体変換なし。
- AC7: pass（子scoped範囲）— taskcheck/cross、scoped pure/IO/CLI/browser/negative controlの証拠を記録。外部smoke/子fresh finalは後記。全体受入とは扱わない。
- AC3/AC8: この子で全受入しない。管理操作/実serverは02、全体手順と着地は親。

## 失敗の証跡
正式test R1では失敗は発生していない。coding中の失敗と修正前/負対照の生出力は以下の該当節・raw txtに保存してあり、正式合否件数と混ぜない。

## 起動確認（smoke）
committed外部worktree `e186548fad7abb2fbc75fd1e256765fa0ade57ed`の独立targetで既存`--package-format`を実行する。子はこの経路へ限定し、全21の結合smokeは親へ残す。実行結果は`t5-external-smoke.txt`へ保存する。

結果はGO。外部worktreeは前後clean。aidevは子からのsmoke記録を親へ集約した。mainの一時configをexact bytes復元し、前後SHA256は`169880a85d393020b5ee6a7139f006a8c6b7481fdb670e2092952d891cc4d71c`、恒久21項目は変更なし。raw出力の末尾:

```text
native: actual SDK files, independent hashes, inert pack/inspect, disabled install/list/update in both scopes passed
javascript: actual SDK files, independent hashes, inert pack/inspect, disabled install/list/update in both scopes passed
smoke: pass (exit 0)
```

R2は修正commit `951826292e7dadd5cc12acabb8c15703d0224d2a`へcleanな外部worktreeを進めて同経路を再実行しGO（`t5-external-smoke-r2.txt`）。外部は前後clean、main configは同じSHA256へexact復元、親に2回目のsmoke記録を保存した。上記2行のSDK検査と`smoke: pass (exit 0)`を再確認した。

## 未検証の穴（skip / 環境不足）
- enable/disable/removeと実server checked resolver、実Rust/Node/current画面grant/承認/失効を含む結合は兄弟02と親で完成・検証する。子のproducer/core結果から受入済みとしない。
- browser全58件/外部全21smokeは親統合で行う。この子は新DTOの実画面1件へ限定した。
- 他OS実機、正式PSS/RSS/CPU/latency、署名/OS sandbox、同一UIDの検査後改変封鎖は未検証または対象外。
- service routingや残るnative移行全体は未完了。子のreview完了で停止せず次へ進む。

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

## T3 開発中の検証
新規managed integration8件でRust/Node×user/project、disabled/inert、更新の新UUIDと旧code保持、manual登録保護、空/missing/invalid一覧、payload改変/extra/link/mode/missing、元header digest、target不一致/source link/別rootコピー/alias拒否を確認。listの正常headerは常にunverifiedで、payload改変を検査済みに見せない。

private gate unit7件でcaller drop、登録前deadline、commit中deadline/実lease/公開effect、同時登録編集、commit内artifact置換・同size payload変更、独立Store間同version競合を確認。completed artifactは取消・競合でも残り、monitorはpublic登録effectと独立して配置状態を保持する。

開発中にmanifest fixtureの必須description不足で5件がShapeになりfixtureを訂正した。commit内改変testの初版はfileを長くしてTooLargeになったため、hashだけの再検証を確認できるよう同size内容へ訂正した（製品側変更なし）。初回の非同期状態not_created assertもworkerとの競合を避けUUID検査へ変更した。

5負対照は他build/点検停止中に一箇所ずつ変更し、実再buildで指定testのFAILEDを確認した。生出力`t3-negative-*.txt`。全てbytes exact復元。

|保護|対象test|復元SHA256|
|---|---|---|
|元headerを含む全digest|original_header_digest_is_verified_even_when_valid_payload_hashes_match|97fe34a46571144b3fd2d51946fe5f3d6edbcce9113547af6e1a4f149a726683|
|scope/rootへのbinding|metadata_missing_invalid_target_scope_and_root_aliases_fail_without_execution|同上|
|厳密inventory|payload_tamper_is_unverified_in_list_and_rejected_by_full_verification|同上|
|準備前source CAS|concurrent_registration_edit_is_preserved_with_completed_artifact_report|de6416dbab9f9935eef417ea974e75218575e937e3e2192f97749f801013d93d|
|commit内内容再検証|payload_change_inside_commit_is_rechecked_before_registration_publication|同上|

T3の最初の全package検証47 unique（既存32+新規15）/clippy/fmt/min featureは通過。その後taskcheck R1で既存.sodaの置換を自己初期化として採用するshould1件を検知した。private after_sourceで既存.sodaを移動する再現testを追加し、修正前に指定testがFAILEDとなった（`t3-before-fix-project-directory.txt`）。安定Snapshotのscope_directory_existsで既存とmissingを区別する修正後、当該testと通常Rust/Node×user/project初期作成、host同Context4件/clippy/fmtが通過。

修正guardだけを外した再負対照でも同testのFAILEDを確認し、exact bytes/SHA256 `70b3c8b4b7a9fea95dbd8af19538e4ff5028b3acf81ca3385edbb8571b2f58c3`復元・再build後に通過した（`t3-negative-project-directory.txt`）。新規回帰1件を加えpackage対象は48 unique。修正後の再実行は影響範囲へ限定した。

## T4 開発中の検証
CLIへinstall/listを接続し、signal setup→受付→既存observerの実settlement待ちを共有。管理errorは固定kind、installのartifact monitorは期限/取消/IO/出力失敗にもJSONへ残す。VueはSome/current未管理をstrict unionとして読み、実画面の確認・保存・再読取で参照を保持する。

Sodactl29 unique（driver5/debug4/lines3/pack-inspect6/管理CLI6/server client5）通過。新管理CLIはRust/Node×user/project、明示scope/read無副作用、manual/current不正保護、更新と旧code保持、header missing/list未検証、stdout切断、実SIGINT/SIGTERM/1ms deadlineをprivate HOME/cwd/stateだけで確認した。frontend純粋16件/typecheck/build通過。実Rust release serverで現在app.js bytesをharnessが照合し、新browser test「current managed metadata survives actual screen read confirmation and save」が通過。合計46 unique。他のbrowser全体・実パッケージ起動は親/兄弟へ残す。

開発中は未使用importを削除した。build対象のpackage/example名誤記によるコマンド失敗後、Cargo.tomlと実fixture名を照合し正しいserver/fixtureをbuildした。viteの既存500kB chunk警告は残り、正式PSS/CPU測定の代わりにはしない。

3負対照を単独で実行し、Rustは実cargo rebuildで指定testのFAILED、Vueは新Vitest processのsource importでFAILを確認した（`t4-negative-*.txt`）。finallyでbytes exact復元し、再build後のscoped tests/clippy/fmt/typecheckを通した。既に作成したserved assetは源sourceのexact復元と一致し、負対照中にE2E/asset buildは行っていない。

|保護|対象test|復元SHA256|
|---|---|---|
|stdout失敗時の配置情報保持|lost_stdout_still_reports_published_registration_and_retained_artifact_on_stderr|58caa2fbede4601389356f742c754ff1c68ec8252754bf59b551bb44d56e8326|
|明示scope必須|scopes_are_explicit_and_invalid_flags_or_readonly_listing_do_not_initialize|同上|
|Vue managed値検証|preserves current managed references and rejects malformed package metadata|31be1e0722a672e21b3909fe99d0674cc4c9b8e1bbcd18a4ae9f36e037801a82|

## 正式review R1差戻しの修正証跡
root metadataの変更を自己初期化とともに採用するshould1件を受け、coding/test承認を取り消してcodingを再開した。同じ条件のrootと自己作成scope directoryのmodeを変える2件を修正前に実rebuildでFAILEDと確認した（`t5-before-fix-directory-metadata.txt`）。ConfigSnapshotに安定source readのroot/scope metadataを保持し、identity/uid/mode/typeの対応を確認するよう修正した。directory時刻は配置でも変わるのでsource versionと同じく比較しない。

修正後2件とhost同Context4件/clippy通過。追加比較guardだけを外す負対照でも2件FAILEDを確認し（`t5-negative-directory-metadata.txt`）、source bytes exact/SHA256 `6ec3731752b0456ce94657227a0a72f66c3bf55071341811929abddac4799bee`復元後の実rebuildで2件通過した。負対照中のunused警告は保護を外したことによるもので、復元後clippyで確認する。これらは正式test R1の失敗へ混ぜず、review差戻しからの修正として記録する。

恒久Python driverをtest-onlyで拡張し、releaseの実Rust SDK observerと完全なNode SDK file集合をpack/inspect/install/list/updateした。配置bytes/bit/元header/digest、無効登録、両scope、旧code保持を独立Pythonで照合した。既存21番目のsmoke経路が包含するため、新しい二重smoke項目は足さない（D5）。生出力:

```text
native: actual SDK files, independent hashes, inert pack/inspect, disabled install/list/update in both scopes passed
javascript: actual SDK files, independent hashes, inert pack/inspect, disabled install/list/update in both scopes passed
```
