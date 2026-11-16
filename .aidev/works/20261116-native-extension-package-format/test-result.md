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
