# 検証記録: current package作成/検査

## T1 初期fixture
lockのcrate依存追加はoffline更新後にlockedで検証する。初回bind試験はallow順をenum宣言順と誤想定して失敗。現在Entry::finishはas_strの辞書順へ正規化するため、期待値を現在契約へ修正する。product変更は不要。
```text
   Compiling sodashitsu-protocol v0.1.0 (/workspaces/sodashiitsu-rust/crates/protocol)
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.27s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-extension-package/61630442929f7f15/out/sodashitsu_extension_package-61630442929f7f15)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests/manifest.rs (target/debug/build/sodashitsu-extension-package/e2ff7c828575cf87/out/manifest-e2ff7c828575cf87)

running 7 tests
test casefold_duplicates_and_casefold_file_ancestors_are_rejected ... ok
test binding_is_always_disabled_and_preserves_current_fields_and_scope ... FAILED
test current_manifest_defaults_roundtrip_and_redacted_debug ... ok
test unknown_versions_fields_invalid_unicode_json_and_duplicate_keys_are_rejected ... ok
test native_target_requires_executable_entry_and_exact_matching_binding ... ok
test portable_paths_reject_escape_reserved_names_depth_and_file_prefix_collisions ... ok
test metadata_versions_file_count_and_current_registration_limits_are_enforced ... ok

failures:

---- binding_is_always_disabled_and_preserves_current_fields_and_scope stdout ----

thread 'binding_is_always_disabled_and_preserves_current_fields_and_scope' (525505) panicked at crates/extension-package/tests/manifest.rs:61:9:
assertion `left == right` failed
  left: Array [String("agent-start"), String("desktop-agent"), String("script-html")]
 right: Array [String("script-html"), String("agent-start"), String("desktop-agent")]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    binding_is_always_disabled_and_preserves_current_fields_and_scope

test result: FAILED. 6 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-package --test manifest`
```

## T1 manifest/bind
- locked test7 passed/failed0/skip0、scoped clippy -Dwarnings/fmt pass。unknown/version/duplicate/UTF8/BOM/surrogate・64KiB exact/over/depth/node、paths/casefold/prefix/portable予約名、metadata/128files/current args/権限・View、6native targets/不一致・disabled/scopeを確認。最初のclippy collapsible_ifは最小整形、未使用の将来依存はT2/T4まで追加しない。
- disabled/casefold/components/targetの各単一保護を実Rust rebuildしてnamed試験がFAILED、元bytes/SHA256 `10273020e10a051fd35d024ed14edcccfba8e12714dd333fafba7bb5a47780fc`へ厳密復元→rebuild正対照通過。最初のparent-path単独matches除去はpassedで負対照を捕捉していない（t1-negative-parent-path.txt）。末尾dot拒否も同じ入力を守るため、component判定一つを外した負対照へ変更しFAILEDを確認した。

### T1 raw negative: disabled
```text
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.53s
     Running tests/manifest.rs (target/debug/build/sodashitsu-extension-package/e2ff7c828575cf87/out/manifest-e2ff7c828575cf87)

running 1 test
test binding_is_always_disabled_and_preserves_current_fields_and_scope ... FAILED

failures:

---- binding_is_always_disabled_and_preserves_current_fields_and_scope stdout ----

thread 'binding_is_always_disabled_and_preserves_current_fields_and_scope' (528565) panicked at crates/extension-package/tests/manifest.rs:48:9:
assertion failed: !entry.enabled()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    binding_is_always_disabled_and_preserves_current_fields_and_scope

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-package --test manifest`
```

### T1 raw negative: casefold
```text
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.47s
     Running tests/manifest.rs (target/debug/build/sodashitsu-extension-package/e2ff7c828575cf87/out/manifest-e2ff7c828575cf87)

running 1 test
test casefold_duplicates_and_casefold_file_ancestors_are_rejected ... FAILED

failures:

---- casefold_duplicates_and_casefold_file_ancestors_are_rejected stdout ----

thread 'casefold_duplicates_and_casefold_file_ancestors_are_rejected' (528957) panicked at crates/extension-package/tests/manifest.rs:189:33:
called `Result::unwrap_err()` on an `Ok` value: Manifest { kind: "javascript", files: 2, .. }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    casefold_duplicates_and_casefold_file_ancestors_are_rejected

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-package --test manifest`
```

### T1 raw negative: components
```text
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.53s
     Running tests/manifest.rs (target/debug/build/sodashitsu-extension-package/e2ff7c828575cf87/out/manifest-e2ff7c828575cf87)

running 1 test
test portable_paths_reject_escape_reserved_names_depth_and_file_prefix_collisions ... FAILED

failures:

---- portable_paths_reject_escape_reserved_names_depth_and_file_prefix_collisions stdout ----

thread 'portable_paths_reject_escape_reserved_names_depth_and_file_prefix_collisions' (531809) panicked at crates/extension-package/tests/manifest.rs:160:9:
/escape.mjs
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    portable_paths_reject_escape_reserved_names_depth_and_file_prefix_collisions

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-package --test manifest`
```

### T1 raw negative: target
```text
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.53s
     Running tests/manifest.rs (target/debug/build/sodashitsu-extension-package/e2ff7c828575cf87/out/manifest-e2ff7c828575cf87)

running 1 test
test native_target_requires_executable_entry_and_exact_matching_binding ... FAILED

failures:

---- native_target_requires_executable_entry_and_exact_matching_binding stdout ----

thread 'native_target_requires_executable_entry_and_exact_matching_binding' (532186) panicked at crates/extension-package/tests/manifest.rs:93:22:
called `Result::unwrap_err()` on an `Ok` value: Entry { kind: "native", views: 0, .. }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    native_target_requires_executable_entry_and_exact_matching_binding

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-package --test manifest`
```

## T2 container/Builder
- locked14unique passed/failed0/skip0（T1manifest7+T2bundle7）、scoped clippy -Dwarnings/fmt pass。borrowed rawbinary/空file/Unicode metadata、strict header128KiB exact/over/depth/node、magic/version/旧JSON拒否・file順/個数/bytes/hash・切断/余剰、128files、8MiB/fileと32MiB全体exact/+1、Builder不足/poison、metadata非payload/Debug非漏洩を確認。
- hash照合/record path対応/最終container cap/Builder poisonの単一保護を各actual Rust rebuildして負対照FAILED、元bytes/SHA256 `944155375995c7010c133080a33889dafdf038dcaf80cd054cf37311082b25f5`へ厳密復元→rebuild正対照passed。巨大Vecをpanicで全文dumpしないassertionを用いた。

### T2 raw negative: integrity
```text
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.62s
     Running tests/bundle.rs (target/debug/build/sodashitsu-extension-package/fc555ccfa50c8713/out/bundle-fc555ccfa50c8713)

running 1 test
test hashes_association_record_order_count_and_lengths_are_validated_before_exposure ... FAILED

failures:

---- hashes_association_record_order_count_and_lengths_are_validated_before_exposure stdout ----

thread 'hashes_association_record_order_count_and_lengths_are_validated_before_exposure' (572398) panicked at crates/extension-package/tests/bundle.rs:158:42:
called `Result::unwrap_err()` on an `Ok` value: Package { bytes: 563, files: 2, .. }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    hashes_association_record_order_count_and_lengths_are_validated_before_exposure

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-package --test bundle`
```

### T2 raw negative: association
```text
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.55s
     Running tests/bundle.rs (target/debug/build/sodashitsu-extension-package/fc555ccfa50c8713/out/bundle-fc555ccfa50c8713)

running 1 test
test hashes_association_record_order_count_and_lengths_are_validated_before_exposure ... FAILED

failures:

---- hashes_association_record_order_count_and_lengths_are_validated_before_exposure stdout ----

thread 'hashes_association_record_order_count_and_lengths_are_validated_before_exposure' (572845) panicked at crates/extension-package/tests/bundle.rs:176:47:
called `Result::unwrap_err()` on an `Ok` value: Package { bytes: 563, files: 2, .. }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    hashes_association_record_order_count_and_lengths_are_validated_before_exposure

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-package --test bundle`
```

### T2 raw negative: container-limit
```text
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.61s
     Running tests/bundle.rs (target/debug/build/sodashitsu-extension-package/fc555ccfa50c8713/out/bundle-fc555ccfa50c8713)

running 1 test
test exact_file_and_global_byte_limits_include_header_and_one_over_is_rejected ... FAILED

failures:

---- exact_file_and_global_byte_limits_include_header_and_one_over_is_rejected stdout ----

thread 'exact_file_and_global_byte_limits_include_header_and_one_over_is_rejected' (573318) panicked at crates/extension-package/tests/bundle.rs:273:13:
assertion failed: matches!(builder.finish(), Err(Error::Limit))
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    exact_file_and_global_byte_limits_include_header_and_one_over_is_rejected

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 1.56s

error: test failed, to rerun pass `-p sodashitsu-extension-package --test bundle`
```

### T2 raw negative: poison
```text
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.50s
     Running tests/bundle.rs (target/debug/build/sodashitsu-extension-package/fc555ccfa50c8713/out/bundle-fc555ccfa50c8713)

running 1 test
test failed_push_poison_is_permanent_and_finish_requires_every_declared_file ... FAILED

failures:

---- failed_push_poison_is_permanent_and_finish_requires_every_declared_file stdout ----

thread 'failed_push_poison_is_permanent_and_finish_requires_every_declared_file' (573882) panicked at crates/extension-package/tests/bundle.rs:221:42:
called `Result::unwrap_err()` on an `Ok` value: ()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    failed_push_poison_is_permanent_and_finish_requires_every_declared_file

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 6 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-package --test bundle`
```

## T3 初期IO境界の回帰証跡
source根の末尾slash/dotでsymlink_metadataの最終link判定を回避できること、存在しない出力名の末尾dotをPath::file_name/parentで組み直すと要求したdirectory/.ではなく通常fileを公開することをactual IOで確認。既存directoryだけの最初の出力試験はConditionChangedとInvalidPathの分類差を捕捉したため、存在しない出力先へ強化し、成功してしまう失敗を確認してから修正する。

### raw before-fix: root-alias
```text
   Compiling sodashitsu-protocol v0.1.0 (/workspaces/sodashiitsu-rust/crates/protocol)
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.04s
     Running tests/io.rs (target/debug/build/sodashitsu-extension-package/bd600ba8ed9df50e/out/io-bd600ba8ed9df50e)

running 1 test
test source_leaf_symlink_with_trailing_slash_or_dot_is_always_rejected ... FAILED

failures:

---- source_leaf_symlink_with_trailing_slash_or_dot_is_always_rejected stdout ----

thread 'source_leaf_symlink_with_trailing_slash_or_dot_is_always_rejected' (585197) panicked at crates/extension-package/tests/io.rs:163:14:
called `Result::unwrap_err()` on an `Ok` value: Ok(PackReport { files: 2, bytes: 649, .. })
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    source_leaf_symlink_with_trailing_slash_or_dot_is_always_rejected

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-package --test io`
```

### raw before-fix: output-alias
```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.04s
     Running tests/io.rs (target/debug/build/sodashitsu-extension-package/bd600ba8ed9df50e/out/io-bd600ba8ed9df50e)

running 1 test
test nonliteral_output_basename_never_retargets_to_a_child_file ... FAILED

failures:

---- nonliteral_output_basename_never_retargets_to_a_child_file stdout ----

thread 'nonliteral_output_basename_never_retargets_to_a_child_file' (585335) panicked at crates/extension-package/tests/io.rs:182:9:
assertion `left == right` failed
  left: ConditionChanged
 right: InvalidPath
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    nonliteral_output_basename_never_retargets_to_a_child_file

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-package --test io`
```

### raw before-fix: output-missing-alias
```text
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.52s
     Running tests/io.rs (target/debug/build/sodashitsu-extension-package/bd600ba8ed9df50e/out/io-bd600ba8ed9df50e)

running 1 test
test nonliteral_output_basename_never_retargets_to_a_child_file ... FAILED

failures:

---- nonliteral_output_basename_never_retargets_to_a_child_file stdout ----

thread 'nonliteral_output_basename_never_retargets_to_a_child_file' (586766) panicked at crates/extension-package/tests/io.rs:182:54:
called `Result::unwrap_err()` on an `Ok` value: Ok(PackReport { files: 2, bytes: 649, .. })
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    nonliteral_output_basename_never_retargets_to_a_child_file

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-package --test io`
```

## T3 所有試験の初回停止
private blocking gateを保持したままpaused Tokio clockでtimeout futureの自動進行を待った2試験が停止。5試験はpassedだが全体passとは数えず、テスト子PID591453だけSIGTERMで終了した。IO所有の終端未完了と混同せず、fixtureのready未成立を一回のpollで観測する試験へ修正して再実行する。
```text
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.12s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-extension-package/77c63802c823904c/out/sodashitsu_extension_package-77c63802c823904c)

running 7 tests
test io::tests::cleanup_failure_preserves_published_effect_and_unknown_staging_entry ... ok
test io::tests::concurrent_target_creation_wins_without_any_overwrite ... ok
test io::tests::file_changed_after_open_is_not_packed_as_a_stable_read ... ok
test io::tests::source_root_replacement_before_publication_is_rejected ... ok
test io::tests::dropped_caller_keeps_pool_slot_and_actual_file_fd_until_worker_releases ... ok
test io::tests::accepted_commit_survives_cancel_and_deadline_and_reports_real_publication has been running for over 60 seconds
test io::tests::deadline_before_commit_retains_prepared_staging_until_actual_cleanup has been running for over 60 seconds
error: test failed, to rerun pass `-p sodashitsu-extension-package --lib`

Caused by:
  process didn't exit successfully: `/workspaces/sodashiitsu-rust/target/debug/build/sodashitsu-extension-package/77c63802c823904c/out/sodashitsu_extension_package-77c63802c823904c` (signal: 15, SIGTERM: termination signal)
```

## T3 実IO/所有 最終結果
- io feature locked30unique passed/failed0/skip0（manifest7/container7/実IO8/private所有8）。io/pureそれぞれscoped clippy -Dwarningsとfmt pass。宣言外秘密非読取/非実行、private出力mode/Current metadata、root/子link・FIFO・mode・file/総量、既存file/link/directory非置換、actual read変更/root変更・公開中root変更・target raceとcleanup不明entry保持を確認。
- accepted caller dropで実file FDとpool枠を終端まで保持、precommit deadlineはprepared staging cleanupまで保持、開始済commitはcancel/deadline後もPendingWriteでactual publicationを観測。上のpaused-clock停止はrootがexact Tokio原典を照合し、単回pollへ修正後8private試験passed（t3-ownership-final-2.txt）。helper名のshadowによる初回compile失敗はt3-ownership-final.txt、修正後通過。停止した試験PID591453の所有fixture2件だけを検証後削除（t3-stopped-fixture-cleanup.json）、実環境不変更。
- source leaf normalization/output literal leaf/read_stable/CreateOnly/final root確認の単一保護をactual rebuildして各negative FAILED、元bytes/SHA256 `c1f7b49d0329d95e0b7367cc4640a3f05fb9cf8a54803b8947b778ce9b5c69c7`へ厳密復元→rebuild正対照passed。

### T3 raw negative: source-leaf
```text
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.66s
     Running tests/io.rs (target/debug/build/sodashitsu-extension-package/bd600ba8ed9df50e/out/io-bd600ba8ed9df50e)

running 1 test
test source_leaf_symlink_with_trailing_slash_or_dot_is_always_rejected ... FAILED

failures:

---- source_leaf_symlink_with_trailing_slash_or_dot_is_always_rejected stdout ----

thread 'source_leaf_symlink_with_trailing_slash_or_dot_is_always_rejected' (601216) panicked at crates/extension-package/tests/io.rs:163:14:
called `Result::unwrap_err()` on an `Ok` value: Ok(PackReport { files: 2, bytes: 649, .. })
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    source_leaf_symlink_with_trailing_slash_or_dot_is_always_rejected

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-package --test io`
```

### T3 raw negative: output-leaf
```text
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.63s
     Running tests/io.rs (target/debug/build/sodashitsu-extension-package/bd600ba8ed9df50e/out/io-bd600ba8ed9df50e)

running 1 test
test nonliteral_output_basename_never_retargets_to_a_child_file ... FAILED

failures:

---- nonliteral_output_basename_never_retargets_to_a_child_file stdout ----

thread 'nonliteral_output_basename_never_retargets_to_a_child_file' (601810) panicked at crates/extension-package/tests/io.rs:182:54:
called `Result::unwrap_err()` on an `Ok` value: Ok(PackReport { files: 2, bytes: 649, .. })
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    nonliteral_output_basename_never_retargets_to_a_child_file

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-package --test io`
```

### T3 raw negative: stable-read
```text
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.53s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-extension-package/77c63802c823904c/out/sodashitsu_extension_package-77c63802c823904c)

running 1 test
test io::tests::file_changed_after_open_is_not_packed_as_a_stable_read ... FAILED

failures:

---- io::tests::file_changed_after_open_is_not_packed_as_a_stable_read stdout ----

thread 'io::tests::file_changed_after_open_is_not_packed_as_a_stable_read' (602329) panicked at crates/extension-package/src/io.rs:433:14:
called `Result::unwrap_err()` on an `Ok` value: Ok(PackReport { files: 1, bytes: 440, .. })
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    io::tests::file_changed_after_open_is_not_packed_as_a_stable_read

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-package --lib`
```

### T3 raw negative: create-only
```text
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.58s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-extension-package/77c63802c823904c/out/sodashitsu_extension_package-77c63802c823904c)

running 1 test
test io::tests::concurrent_target_creation_wins_without_any_overwrite ... FAILED

failures:

---- io::tests::concurrent_target_creation_wins_without_any_overwrite stdout ----

thread 'io::tests::concurrent_target_creation_wins_without_any_overwrite' (602807) panicked at crates/extension-package/src/io.rs:466:14:
called `Result::unwrap_err()` on an `Ok` value: Ok(PackReport { files: 1, bytes: 414, .. })
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    io::tests::concurrent_target_creation_wins_without_any_overwrite

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-package --lib`
```

### T3 raw negative: root-commit
```text
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.48s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-extension-package/77c63802c823904c/out/sodashitsu_extension_package-77c63802c823904c)

running 1 test
test io::tests::source_root_replacement_inside_commit_prevents_atomic_publication ... FAILED

failures:

---- io::tests::source_root_replacement_inside_commit_prevents_atomic_publication stdout ----

thread 'io::tests::source_root_replacement_inside_commit_prevents_atomic_publication' (603272) panicked at crates/extension-package/src/io.rs:485:14:
called `Result::unwrap_err()` on an `Ok` value: Ok(PackReport { files: 1, bytes: 414, .. })
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    io::tests::source_root_replacement_inside_commit_prevents_atomic_publication

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-extension-package --lib`
```

## T4 開始済commitの期限分類の回帰
実PreparedWriteをcommit内で保留し期限後に完了させると、CLI driverが公開済みeffectを保持しても終了コードを0へ丸めた。設計の124と異なることをactual IOの修正前FAILEDで確認し、PendingWriteを待った後も期限分類を保持する。
```text
   Compiling tokio v1.54.1
   Compiling sodashitsu-protocol v0.1.0 (/workspaces/sodashiitsu-rust/crates/protocol)
   Compiling sodashitsu-domain v0.1.0 (/workspaces/sodashiitsu-rust/crates/domain)
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
   Compiling hyper v1.12.0
   Compiling tokio-rustls v0.26.6
   Compiling tower v0.5.3
   Compiling sodashitsu-persist v0.1.0 (/workspaces/sodashiitsu-rust/crates/persist)
   Compiling tower-http v0.6.11
   Compiling sodashitsu-extension-package v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-package)
   Compiling hyper-util v0.1.21
   Compiling hyper-rustls v0.27.10
   Compiling reqwest v0.13.5
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 6.09s
     Running unittests src/main.rs (target/debug/build/sodactl/0a524d04e5481b1a/out/sodactl-0a524d04e5481b1a)

running 1 test
test plugin::tests::deadline_inside_commit_preserves_publication_and_returns_124 ... FAILED

failures:

---- plugin::tests::deadline_inside_commit_preserves_publication_and_returns_124 stdout ----

thread 'plugin::tests::deadline_inside_commit_preserves_publication_and_returns_124' (619485) panicked at crates/sodactl/src/plugin.rs:522:9:
assertion `left == right` failed
  left: 0
 right: 124
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    plugin::tests::deadline_inside_commit_preserves_publication_and_returns_124

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

## T4 CLI / 実SDK payload
- sodactl全23unique passed/failed0/skip0（新driver5/実plugin CLI6、既存debug4/lines3/server-client5）。実minimalenv/HOME/cwdのpack→inspect/JSON・不正flag/重複/衝突/改変/旧JSON拒否/明示timeout、実SIGINT/SIGTERMの捕捉/終了/効果・子reap、private actualIOのsetup順/取消/期限/開始済公開/settlementを確認。workspace all-targets/test-support clippy -Dwarnings/fmt/shell構文通過。
- 現在Rust SDK release binaryとNode SDKのpackage.json/型/実例/全runtime modulesを本物のdataとしてpack/inspect、Python独立のprefix/header/全file SHA/全体SHA・bytes/source一致・衝突/非実行/非登録/破損拒否を確認（t4-sdk-payloads.txt）。導入/起動の試験とは呼ばない。
- pending commitの期限分類保持/setup前非受付/signal取消/actualsettlement待機/published effect保持の単一保護をactual Rust rebuildして各negative FAILED、元bytes/SHA256 `f88680d908211fb35d49b7970ef19c69691ce24a0668818f770783c1a83d3a49`へ厳密復元→rebuild正対照passed。

### T4 raw negative: deadline
```text
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.66s
     Running unittests src/main.rs (target/debug/build/sodactl/0a524d04e5481b1a/out/sodactl-0a524d04e5481b1a)

running 1 test
test plugin::tests::deadline_inside_commit_preserves_publication_and_returns_124 ... FAILED

failures:

---- plugin::tests::deadline_inside_commit_preserves_publication_and_returns_124 stdout ----

thread 'plugin::tests::deadline_inside_commit_preserves_publication_and_returns_124' (657317) panicked at crates/sodactl/src/plugin.rs:522:9:
assertion `left == right` failed
  left: 0
 right: 124
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    plugin::tests::deadline_inside_commit_preserves_publication_and_returns_124

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

### T4 raw negative: setup-order
```text
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.69s
     Running unittests src/main.rs (target/debug/build/sodactl/0a524d04e5481b1a/out/sodactl-0a524d04e5481b1a)

running 1 test
test plugin::tests::signal_setup_failure_never_admits_an_operation ... FAILED

failures:

---- plugin::tests::signal_setup_failure_never_admits_an_operation stdout ----

thread 'plugin::tests::signal_setup_failure_never_admits_an_operation' (657648) panicked at crates/sodactl/src/plugin.rs:416:17:
operation admitted before signal setup
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    plugin::tests::signal_setup_failure_never_admits_an_operation

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

### T4 raw negative: signal-cancel
```text
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.77s
     Running unittests src/main.rs (target/debug/build/sodactl/0a524d04e5481b1a/out/sodactl-0a524d04e5481b1a)

running 1 test
test plugin::tests::interrupt_before_commit_waits_for_real_cleanup_before_returning ... FAILED

failures:

---- plugin::tests::interrupt_before_commit_waits_for_real_cleanup_before_returning stdout ----

thread 'plugin::tests::interrupt_before_commit_waits_for_real_cleanup_before_returning' (657964) panicked at crates/sodactl/src/plugin.rs:442:13:
assertion `left == right` failed
  left: Cancelled
 right: AlreadyCancelled
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    plugin::tests::interrupt_before_commit_waits_for_real_cleanup_before_returning

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

### T4 raw negative: settlement
```text
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
warning: unused variable: `state`
   --> crates/sodactl/src/plugin.rs:211:28
    |
211 |         Outcome::Cancelled(state) | Outcome::TimedOut(state) => {
    |                            ^^^^^                      ^^^^^
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default
help: if this is intentional, prefix it with an underscore
    |
211 |         Outcome::Cancelled(_state) | Outcome::TimedOut(_state) => {
    |                            +                           +

warning: `sodactl` (bin "sodactl" test) generated 1 warning (run `cargo fix --bin "sodactl" -p sodactl --tests` to apply 1 suggestion)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.71s
     Running unittests src/main.rs (target/debug/build/sodactl/0a524d04e5481b1a/out/sodactl-0a524d04e5481b1a)

running 1 test
test plugin::tests::interrupt_before_commit_waits_for_real_cleanup_before_returning ... FAILED

failures:

---- plugin::tests::interrupt_before_commit_waits_for_real_cleanup_before_returning stdout ----

thread 'plugin::tests::interrupt_before_commit_waits_for_real_cleanup_before_returning' (658280) panicked at crates/sodactl/src/plugin.rs:444:13:
assertion failed: !observed.is_finished()
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    plugin::tests::interrupt_before_commit_waits_for_real_cleanup_before_returning

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```

### T4 raw negative: published-effect
```text
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.76s
     Running unittests src/main.rs (target/debug/build/sodactl/0a524d04e5481b1a/out/sodactl-0a524d04e5481b1a)

running 1 test
test plugin::tests::interrupt_inside_commit_waits_and_preserves_the_published_effect ... FAILED

failures:

---- plugin::tests::interrupt_inside_commit_waits_and_preserves_the_published_effect stdout ----

thread 'plugin::tests::interrupt_inside_commit_waits_and_preserves_the_published_effect' (658577) panicked at crates/sodactl/src/plugin.rs:474:9:
assertion `left == right` failed
  left: None
 right: Replaced
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    plugin::tests::interrupt_inside_commit_waits_and_preserves_the_published_effect

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodactl --bin sodactl`
```
