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

## 正式test / 受け入れ基準ごとの判定
- AC1: pass — strict Manifest/Packageと現在target/metadataをparse/serializeし、非実行inspect/全体・個別SHAの実CLI/Python独立照合を確認。
- AC2: pass — 現在Entry bindのscope/disabled/権限・View維持・target不一致、実Rust release SDKと全runtime modulesを含むNode SDKを可搬dataとして作成/検査。既存SDK/host21smoke回帰無し。
- AC3: pass — strict JSON/schema/UTF8/duplicate/深さ/node、portable/casefold/prefix path、symlink/FIFO/permissions、record過不足/hash/切断/余剰、8MiB/file/32MiB全体とheader exact/overを確認。
- AC4: pass — local CLIの明示source/output/inputだけを扱い、minimalenv/private HOME/実process/無資格情報でもJSON結果、宣言外の秘密非収集、非実行/非登録を確認。
- AC5: pass — actualFD/worker/pool/staging/target race/root変更、cancel/deadline/accepted commit/PendingWrite/cleanup失敗とeffect、実SIGINT/SIGTERM/124/130/143・衝突非置換を確認。単一保護のactual rebuild負対照と厳密復元後の正対照通過。
- AC6: test部分pass — package30+CLI23と既存153の206unique passed/failed0/skip0。workspace alltargets/test-support clippy/fmt、重要T1–T4/cross指摘0、committed外部21smoke passed。正式fresh finalは次review工程で実施し結果を追記する。
- AC7: pass — docs/extension-packagesとSDK/host導線・実例・limits/hash/IO/OS制約を整備。install/台帳/有効化/削除・業務servicesは親T7で未完了を保持しdeliver時同期する。

## 起動確認（smoke）
- committed product head d6a1e35d42c24bda559f91884e66be18811ad0c8の別worktree/別targetで全21本passed。configを元bytes/SHA256 `169880a85d393020b5ee6a7139f006a8c6b7481fdb670e2092952d891cc4d71c`へ厳密復元、external worktree status空（external-env.json）。
- 自動試験206unique: 既存153（Node SDK39/Node実server2/RustSDK26/Rust実server2/extensions23/topology4/browser57）とpackage30、sodactl23（新driver5/newplugin6/既存CLI12）。script内assertionを試験数へ水増しせず、同ケースのdebug/releaseや再検証は重複加算しない。
```text
smoke: 20261116-native-extension-package-format
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --auth
native auth smoke: pass (production auth, fresh/login/cookie/save/restart/reset/logout)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --session
native session smoke: pass (fresh UUID/workspace/panes/split/group/focus/roundtrip/invalid-reference)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --frames
native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; 15 invocations)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --lines
native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; 7 invocations)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --streams
native streams smoke: pass (UTF8/CRLF/BOM/chunk/overflow/recovery/logs/sanitize/EOF)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --json
native JSON smoke: pass (standard Value/UTF8/integer/f64/roundtrip/duplicate/node/output limits)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --rpc
native RPC smoke: pass (owned values/integer/Unicode/reply/notification/queue/limits/reset/stop)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --state
native extension state smoke: pass (current schema/keys/roundtrip/enable/retention/strict reject)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --registration
native registration smoke: pass (Node/native argv/main-view/views/permissions/defaults/roundtrip/strict reject)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --trust
native trust smoke: pass (fingerprint/scope/key/approve/deny/previous/roundtrip/revoke/current schema)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation; versioned add/replace/remove/conflict/no-op/missing-project/empty-document passed; no extension executed
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --controller
controller smoke: 2 explicit runtimes; hello, panes, features, errors, restart, screen-only disable and shutdown passed
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --launch
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
launch smoke: native, Node PATH resolution and explicit_shell shell; environment, argv, NDJSON and EOF passed
explicit custom runtime executed: True
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --terminal
native terminal smoke: Unicode, buffers/history, checkpoint/reset, owner/replica, complete strings, typed hints, real metrics/status and erase; finite session only
native live PTY smoke passed: Unicode/raw bytes, unique query owner, resize, backpressure/resume, idle synchronized deadline, exit/paused stop and all FD cleanup
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --server
native process smoke: serve/ready, CLI+HTTP+WebSocket login/session/state/logout/revocation, no-proxy, private current state, normal restart, offline rotation, duplicate ownership, SIGTERM, crash/restart, invalid nonoverwrite and LAN rejection: pass
native TLS process smoke passed: HTTPS/WSS, trust/hostname, Secure, CLI, revocation, bounded files, restart, stop, non-overwrite, authenticated native workspace/PTY lifecycle
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --extensions

running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.13s


running 10 tests
..........
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.24s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.58s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --web

Running 57 tests using 1 worker

(node:674773) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/57] tests/browser.spec.ts:8:1 › login, cancel, shell, native Unicode/IME/clipboard, focus and narrow geometry
[2/57] tests/browser.spec.ts:34:1 › stop/cancel/new run/delete and normal restart keep UUIDs without adopting a process
[3/57] tests/browser.spec.ts:46:1 › network reconnect gets a new connection and never replays an old input batch
[4/57] tests/browser.spec.ts:55:1 › malformed current frames stop input until explicit reconnect; logout revokes the other tab
[5/57] tests/browser.spec.ts:64:1 › failed start and oversized paste are visible failures without an implicit fallback
[6/57] tests/browser.spec.ts:71:1 › actual VT history, attributes, alternate screen and enhanced input reach the same raw process
[7/57] tests/browser.spec.ts:110:1 › repeated subscription failures stop automatic reconnect after six attempts
[8/57] tests/browser.spec.ts:117:1 › keyboard alone reaches dialogs, pane selection, history and copy after process exit
[9/57] tests/browser.spec.ts:127:1 › a pending first commit keeps select-all disabled and never focuses an unpainted terminal
[10/57] tests/browser.spec.ts:136:1 › malformed native wide-cell layout closes without rendering or ACK
[11/57] tests/browser.spec.ts:145:1 › workspace tabs add, split, name, reorder and close real panes
[12/57] tests/browser.spec.ts:167:1 › a delayed created pane deleted by another client never leaves the browser on a missing selection
[13/57] tests/browser.spec.ts:180:1 › a delayed add result preserves a manually focused inactive tab after closing the pending dialog
[14/57] tests/browser.spec.ts:191:1 › keyboard alone manages tabs and panes in a narrow viewport without leaking UI keys
[15/57] tests/browser.spec.ts:205:1 › stale dialog targets and malformed topology replies stay visible without retargeting a pane
[16/57] tests/browser.spec.ts:218:1 › a failed late reply keeps a different tab focus and never resends an accepted add
[17/57] tests/browser.spec.ts:227:1 › closing a tab rechecks a changed confirmation set before sending any close
[18/57] tests/browser.spec.ts:238:1 › the server rejects an unseen changed close set before any pane exits and the UI asks again
[19/57] tests/browser.spec.ts:252:1 › a delayed native close event cannot clear a newly reopened confirmation
[20/57] tests/browser.spec.ts:260:1 › nested panes retain their own output, splitter preview cancels, and zoom restores running panes
[21/57] tests/browser.spec.ts:302:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions
[22/57] tests/browser.spec.ts:351:1 › a delayed pane status and first paint preserve a newer keyboard focus on an inactive tab
[23/57] tests/browser.spec.ts:364:1 › a hidden status HTTP read aborts before it can block another panes in-flight unsubscribe
[24/57] tests/browser.spec.ts:386:1 › pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection
[25/57] tests/browser.spec.ts:410:1 › a delayed zoom reply keeps a later keyboard focus on an inactive tab
[26/57] tests/browser.spec.ts:422:1 › closing the selected pane retains the surviving terminal widget and its input ownership
[27/57] tests/browser.spec.ts:434:1 › an accepted resize reports its original pane and run after switching tabs
[28/57] tests/extensions-browser.spec.ts:15:1 › actual Rust and Node peers expose full current registration, logs and explicit saved controls
[29/57] tests/extensions-browser.spec.ts:31:1 › project decisions confirm the actual root and complete JSON, and enabling does not approve it
[30/57] tests/extensions-browser.spec.ts:43:1 › modal traps keyboard, stops observations on close and stays within a 390px viewport
[31/57] tests/extensions-browser.spec.ts:59:1 › an accepted change survives close and reopen without replay or a late focus steal
[32/57] tests/extensions-browser.spec.ts:69:1 › closing an unsubmitted confirmation discards it while retaining no change request
[33/57] tests/extensions-browser.spec.ts:77:1 › returning from details restores the same registration button
[34/57] tests/extensions-browser.spec.ts:82:1 › periodic observation does not repeatedly fetch full registration JSON
[35/57] tests/extensions-browser.spec.ts:89:1 › a changed digest invalidates confirmation and removal falls back to the manager heading
[36/57] tests/extensions-browser.spec.ts:100:1 › a renewed real connection reads a known accepted result after a lost HTTP reply without replay
[37/57] tests/extensions-browser.spec.ts:115:1 › closing a pending registration read aborts it and ignores the late reply after reopen
[38/57] tests/extensions-browser.spec.ts:124:1 › session revocation clears private candidates and operation results from the UI
[39/57] tests/extensions-browser.spec.ts:133:1 › dismissing a completed result retains a keyboard focus inside the modal
[40/57] tests/extensions-browser.spec.ts:139:1 › keyboard alone selects, reads logs, cancels, confirms and returns without leaking PTY input
[41/57] tests/registrations-browser.spec.ts:18:1 › actual Rust and Node registrations save through the UI, preserve complete fields and order, remove and restart
[42/57] tests/registrations-browser.spec.ts:36:1 › project registration shows the resolved destination and still needs separate approval
[43/57] tests/registrations-browser.spec.ts:48:1 › manual source changes conflict without overwrite or replay and retain the submitted input for copying
[44/57] tests/registrations-browser.spec.ts:57:1 › duplicate keys reach native validation unchanged and a malformed source is never repaired by the UI
[45/57] tests/registrations-browser.spec.ts:65:1 › an accepted edit survives close, reopen and lost reply with only known-ID reads and no late focus steal
[46/57] tests/registrations-browser.spec.ts:72:1 › keyboard cancellation, narrow layout and text input stay inside the editor without PTY keys
[47/57] tests/registrations-browser.spec.ts:82:1 › connection renewal keeps a copyable draft but invalidates its old source and never rebinds a new version
[48/57] tests/registrations-browser.spec.ts:93:1 › a closed pending source read is aborted and cannot overwrite a later draft or steal focus
[49/57] tests/registrations-browser.spec.ts:101:1 › automatic result reads stop cumulatively at thirty across reopening and manual reads never restart them
[50/57] tests/registrations-browser.spec.ts:114:1 › session revocation removes private draft and retained registration outcomes before a new login
[51/57] tests/registrations-browser.spec.ts:121:1 › acknowledging a result or discarding a draft leaves keyboard focus inside the editor
[52/57] tests/registrations-browser.spec.ts:127:1 › a manual result read keeps focus inside while its button is disabled and the reply is delayed
[53/57] tests/registrations-browser.spec.ts:134:1 › connection loss during confirmation returns to a disabled copyable draft with focus still inside
[54/57] tests/registrations-browser.spec.ts:142:1 › changing the destination discards an unsubmitted confirmation and read never creates the missing project folder
[55/57] tests/registrations-browser.spec.ts:149:1 › saving identical current content reports no change and preserves original file bytes and permissions
[56/57] tests/registrations-browser.spec.ts:154:1 › a full 64KiB current document crosses the read envelope intact and every entry remains editable
[57/57] tests/registrations-browser.spec.ts:160:1 › one full document-sized entry remains editable when pretty printing would exceed the raw input limit
  57 passed (4.2m)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --topology

running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.00s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --sdk

running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s


running 13 tests
.............
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

sdk: current NDJSON, explicit close with open stdin, actual process exit and permanent stdio claim passed

running 2 tests
..
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.17s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --node-sdk
✔ standard values preserve Unicode, keys, i64/u64 and finite float bits (2.659717ms)
✔ duplicate decoded keys, nonstandard scalars, encoding and syntax fail without payload diagnostics (1.282433ms)
✔ outbound input rejects non-JSON values and never invokes getters, toJSON or proxy traps (4.104106ms)
✔ depth and node budgets stop before parsing invalid large tails (124.463039ms)
✔ directional exact byte budgets stay separate (265.493047ms)
✔ current hello is strict immutable metadata with user and project scope (8.931442ms)
✔ requests use fresh SDK UUIDs and replies preserve absent and explicit null (1.958215ms)
✔ current event shapes reject malformed data instead of treating it as a reply (0.545541ms)
✔ framing keeps split Unicode/CRLF bytes, blank rules and poison on partial EOF (0.955085ms)
✔ framing accepts its exact line limit and releases storage on overrun (35.767152ms)
✔ actual native parser and reply producer preserve Node values and SDK correlation IDs (13.561757ms)
✔ native host accepts the exact four-MiB request and produces an eight-MiB-minus-one reply (215.315522ms)
✔ a small hello arrives without filling 8192 bytes or ending the stream (11.67201ms)
✔ concurrent calls correlate reverse replies and distinguish absent, null and business errors (4.434431ms)
✔ queued Abort resists stopImmediatePropagation and removes only its own listener (1.78298ms)
✔ an admission exception settles the original promise without an orphan rejection or write (1.575247ms)
✔ sent Abort keeps eight tombstones, and a late reply frees only its own slot (4.099778ms)
✔ a blocked write leaves read and deadlines live and never emits expired or cancelled queued lines (104.637822ms)
✔ outgoing bytes include the blocked active writer while admission slots remain available (193.098606ms)
✔ a result arriving before the write callback never releases active bytes or replays the request (183.351445ms)
✔ normal EOF drains coalesced pane events then wakes an empty pending consumer (6.136032ms)
✔ required event overflow preserves existing data and returns the terminal fault once (1.355942ms)
✔ large pane replacement does not deadlock and required event byte overflow is explicit (271.541657ms)
✔ unknown and duplicate reply IDs are terminal and never complete another request (2.251495ms)
✔ truncated input, unexpected hello and nonadvertised events do not recover silently (1.330264ms)
✔ failed constructor closes owned streams and cleanup removes only SDK listeners (11.273131ms)
✔ shutdown observation timeout retains an unfinished write owner until its actual callback (5016.619935ms)
✔ ordinary stream IO errors become fixed Transport diagnostics and resolve outstanding calls as unknown (2.931157ms)
✔ one owned Duplex closes once and repeated completed calls release Abort subscriptions (2.955628ms)
✔ invalid transport mode or options reject before taking ownership (0.486089ms)
✔ a buffer produced synchronously by read(0) cannot exceed the observed input cap or publish hello first (1.024297ms)
✔ a synchronous producer during an empty-buffer pull cannot dispatch data beyond the observed cap (3.144065ms)
✔ actual process stdio close (61.474357ms)
✔ actual process stdio retry (85.00531ms)
✔ actual process stdio eof (63.491255ms)
✔ actual process stdio slow (5143.200727ms)
✔ actual process stdio broken (78.395013ms)
✔ actual process stdio worker (68.730187ms)
✔ actual process stdio unsupported (35.347664ms)
ℹ tests 39
ℹ suites 0
ℹ pass 39
ℹ fail 0
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 5894.552958
node-sdk: current NDJSON, explicit close with open stdin, actual process exit and permanent stdio claim passed

running 2 tests
..
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.38s

$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --package-format

running 8 tests
........
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s


running 8 tests
........
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 5 tests
.....
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 4 tests
....
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s


running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s


running 5 tests
.....
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s

native: actual SDK files, portable current container, independent hashes, no overwrite/execute/register passed
javascript: actual SDK files, portable current container, independent hashes, no overwrite/execute/register passed
smoke: pass (exit 0, 21 本)
```

## 未検証の穴（skip / 環境不足）
- 本workのGNU Linux検証はskip0。pure形式のnative targetは宣言であり他OS実機の動作保証ではない。CLI/実IOの他OS backend、正式PSS/CPU/latency、導入台帳/有効化/削除・業務services/残UIは親で未完了。
- 正式testで新しい失敗・差し戻しは発生していない。実装中のfixture/compile/paused-clock停止/初回負対照の非捕捉と回帰修正前の生出力は上の節/raw artifactsへ残した。source不変の全体test/UI unitを理由なく反復しない。

- AC6最終補完: package_format_final fresh review R1指摘0件。AC7の親同期はdeliverへ同梱し、導入/台帳/有効化/削除へ継続する。
