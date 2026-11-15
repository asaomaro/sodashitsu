# テスト結果: 01-store current登録文書の保存producer

## 実行したもの
- T1 registration 14件成功。T2 persist lib16+files9件成功。T3 persist全47件（compile-fail doctest2件含む）成功。
- T4 `cargo test -p sodashitsu-extension-host --all-features --lib --test registration --test config_edit --test config_files --test state_store --test approval_store`: 70 passed / 0 failed / 0 skipped（各段階の実行なので同じ試験を累積合計しない）。
- T4 `cargo test -p sodashitsu-server --lib runtime::extensions::journal::tests`: 5 passed / 0 failed。
- T4 all-target/all-feature extension-host/server clippy、store-only feature check、workspace fmt成功。T5 public config_smoke example clippy/fmt成功。各コマンドの生出力は同folder t1–t5*.txt。
- T2 child公開race2件、T4 symlink分類1件はfix-only負対照で失敗→source bytes/SHA厳密復元→実再build正対照で成功。負対照実行中に他のedit/build/test/reviewerを重ねていない。

## 受け入れ基準ごとの判定（子scope限定）
- AC1: 保存producer範囲pass。user/project/missing/不正/unsafeのcurrent読取、.soda/lock/fileの作成なし。HTTP selectorと実行不変更の結合は02-api/親。
- AC2: 保存producer範囲pass。native/Node Entryのadd/replace/remove、他Entry/順保持、同値no-op、最後の空文書、再readと既存ConfigStoreによる再load。通常server restart/実peerは02-api/親。
- AC3: 保存producer範囲pass。raw bytes/inode/mode/root/child変更、別Store同token競合、missing-child、新規fileのno-replace、unknown/重複JSON/UTF8/上限/symlink/非regular/permissionsを拒否。
- AC4: 子対象外。保存自体は承認・disabled stateを変更しない。runと権限失効は02-api/親。
- AC5: 保存producer範囲pass。現在Entry/Documentのpure validation、scope/ID一致/duplicate/missing/16件/64KiB/Unicode/args/viewsを検査。
- AC6: 子対象外。Rust trusted locationはDeserializeせず、HTTPの実grant/session/selectorは02-api/親。
- AC7: 保存producer範囲pass。実cooperative lock/WriterGate/Pool、取消settlementと確定中の保留IO、prepare後manual変更のeffect none、lease喪失/cleanup情報、新エラーconsumer分類。HTTP応答喪失/known-ID journal/shutdown leaseは02-api/親。
- AC8: 保存producerの静的検証/実file/例まで。外部committed scope smokeと独立子reviewは以下へ追記。全18smoke・既存Vue40browserは親で実施する。

## 失敗の証跡
以下はcoding中に観測した失敗と負対照の生出力。正式test工程の差し戻しとは区別する。

### t2-staging-first-compile.txt

```text
$ cargo test -p sodashitsu-persist --features io --lib --test files
   Compiling sodashitsu-persist v0.1.0 (/workspaces/sodashiitsu-rust/crates/persist)
error[E0282]: type annotations needed for `std::result::Result<(File, Identity), _>`
   --> crates/persist/src/file.rs:547:9
    |
547 |     let setup = (|| {
    |         ^^^^^
...
557 |             context.cleanup_failed(e.os_code);
    |                                    - type must be known at this point
    |
help: consider giving `setup` an explicit type, where the type for type parameter `E` is specified
    |
547 |     let setup: std::result::Result<_, E> = (|| {
    |              +++++++++++++++++++++++++++

For more information about this error, try `rustc --explain E0282`.
error: could not compile `sodashitsu-persist` (lib) due to 1 previous error
warning: build failed, waiting for other jobs to finish...
error[E0282]: type annotations needed for `std::result::Result<(std::fs::File, file::Identity), _>`
   --> crates/persist/src/file.rs:547:9
    |
547 |     let setup = (|| {
    |         ^^^^^
...
557 |             context.cleanup_failed(e.os_code);
    |                                    - type must be known at this point
    |
help: consider giving `setup` an explicit type, where the type for type parameter `E` is specified
    |
547 |     let setup: std::result::Result<_, E> = (|| {
    |              +++++++++++++++++++++++++++

error: could not compile `sodashitsu-persist` (lib test) due to 1 previous error
```

### child-publication-negative.txt

```text
$ python3 negative-child-publication.py (fix-only reverted build/test)
   Compiling sodashitsu-persist v0.1.0 (/workspaces/sodashiitsu-rust/crates/persist)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.66s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-persist/0a0775da048f3636/out/sodashitsu_persist-0a0775da048f3636)

running 2 tests

thread 'tokio-rt-worker' (3604239) panicked at crates/persist/src/file.rs:705:17:
assertion failed: !created
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'tokio-rt-worker' (3604240) panicked at crates/persist/src/file.rs:664:35:
called `Result::unwrap_err()` on an `Ok` value: (ParentDir { identity: Identity { device: 2096, inode: 1862142 }, .. }, true)

thread 'file::tests::child_publication_does_not_replace_a_competing_empty_directory' (3604237) panicked at crates/persist/src/file.rs:715:9:
assertion failed: matches!(outcome, Outcome::Finished(Ok(())))

thread 'file::tests::child_publication_keeps_its_original_descriptor_after_name_replacement' (3604238) panicked at crates/persist/src/file.rs:676:9:
assertion failed: matches!(outcome, Outcome::Finished(Ok(())))
test file::tests::child_publication_does_not_replace_a_competing_empty_directory ... FAILED
test file::tests::child_publication_keeps_its_original_descriptor_after_name_replacement ... FAILED

failures:

failures:
    file::tests::child_publication_does_not_replace_a_competing_empty_directory
    file::tests::child_publication_keeps_its_original_descriptor_after_name_replacement

test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 14 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p sodashitsu-persist --lib`
```

### t4-initial-tests.txt

```text
$ cargo test -p sodashitsu-extension-host --all-features --test config_edit
   Compiling sodashitsu-persist v0.1.0 (/workspaces/sodashiitsu-rust/crates/persist)
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 7.71s
     Running tests/config_edit.rs (target/debug/build/sodashitsu-extension-host/0146dee77cd560f6/out/config_edit-0146dee77cd560f6)

running 8 tests
test held_cooperative_lock_keeps_worker_owned_until_cancelled_and_settled ... ok
test identical_replace_preserves_raw_bytes_inode_mode_and_version ... ok
test private_non_utf8_locations_are_not_reconstructed_from_display_text ... ok
test scopes_ids_duplicates_and_missing_entries_have_fixed_errors ... ok
test manual_byte_inode_mode_and_parent_changes_reject_the_old_version ... ok
test invalid_unsafe_and_nonregular_current_sources_are_never_replaced ... FAILED
test reads_do_not_initialize_and_real_edits_preserve_other_entries_and_order ... ok
test independent_stores_with_one_version_serialize_and_only_one_edit_wins ... ok

failures:

---- invalid_unsafe_and_nonregular_current_sources_are_never_replaced stdout ----

thread 'invalid_unsafe_and_nonregular_current_sources_are_never_replaced' (3666694) panicked at crates/extension-host/tests/config_edit.rs:285:9:
assertion `left == right` failed: soda-link
  left: ConfigurationUnreadable
 right: ConfigurationUnsafe
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    invalid_unsafe_and_nonregular_current_sources_are_never_replaced

test result: FAILED. 7 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s

error: test failed, to rerun pass `-p sodashitsu-extension-host --test config_edit`
```

### t4-initial-owned.txt

```text
$ cargo test -p sodashitsu-extension-host --all-features --test config_edit --lib store::edit
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
error[E0277]: `?` couldn't convert the error to `sodashitsu_persist::Error`
   --> crates/extension-host/src/store/edit.rs:449:59
    |
449 |                     let expected = inspect(ctx, &location)?.snapshot.version;
    |                                    -----------------------^ the trait `From<StoreError>` is not implemented for `sodashitsu_persist::Error`
    |                                    |
    |                                    this can't be annotated with `?` because it has type `Result<_, StoreError>`
    |
note: `StoreError` needs to implement `Into<sodashitsu_persist::Error>`
   --> crates/extension-host/src/store/mod.rs:38:1
    |
 38 | pub enum StoreError {
    | ^^^^^^^^^^^^^^^^^^^
    = note: the question mark operation (`?`) implicitly performs a conversion on the error value using the `From` trait

error[E0277]: `?` couldn't convert the error to `sodashitsu_persist::Error`
   --> crates/extension-host/src/store/edit.rs:483:55
    |
483 |                 let expected = inspect(ctx, &location)?.snapshot.version;
    |                                -----------------------^ the trait `From<StoreError>` is not implemented for `sodashitsu_persist::Error`
    |                                |
    |                                this can't be annotated with `?` because it has type `Result<_, StoreError>`
    |
note: `StoreError` needs to implement `Into<sodashitsu_persist::Error>`
   --> crates/extension-host/src/store/mod.rs:38:1
    |
 38 | pub enum StoreError {
    | ^^^^^^^^^^^^^^^^^^^
    = note: the question mark operation (`?`) implicitly performs a conversion on the error value using the `From` trait

For more information about this error, try `rustc --explain E0277`.
error: could not compile `sodashitsu-extension-host` (lib test) due to 2 previous errors
```

### config-symlink-negative.txt

```text
$ python3 negative-config-symlink.py (fix-only reverted build/test)
   Compiling sodashitsu-extension-host v0.1.0 (/workspaces/sodashiitsu-rust/crates/extension-host)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.32s
     Running tests/config_edit.rs (target/debug/build/sodashitsu-extension-host/0146dee77cd560f6/out/config_edit-0146dee77cd560f6)

running 1 test

thread 'invalid_unsafe_and_nonregular_current_sources_are_never_replaced' (3675621) panicked at crates/extension-host/tests/config_edit.rs:285:9:
assertion `left == right` failed: soda-link
  left: ConfigurationUnreadable
 right: ConfigurationUnsafe
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test invalid_unsafe_and_nonregular_current_sources_are_never_replaced ... FAILED

failures:

failures:
    invalid_unsafe_and_nonregular_current_sources_are_never_replaced

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-extension-host --test config_edit`
```

## 起動確認（smoke）
T5実装時のrelease exampleによる隔離した終了確認:

```text
$ ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation; versioned add/replace/remove/conflict/no-op/missing-project/empty-document passed; no extension executed
```

正式test工程: product commit `2e4b12cac7da638ad0df0ed172b41466921e8d77` のclean外部worktree、独立Cargo targetでscope限定のaidev smoke成功。CLIは子smokeを親workのmetricsへ記録するため、その1本は子scopeの確認であり親全体受入ではない。全18本は親統合testで改めて実行する。

```text
$ python3 external-smoke-driver.py 2e4b12cac7da638ad0df0ed172b41466921e8d77
smoke: 20261115-native-extension-registration-edit/01-store
note: 起動確認は work 全体の性質なので、記録は親 20261115-native-extension-registration-edit に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && CARGO_TARGET_DIR=/tmp/soda-native-live-external-omw5fkrr/worktree/target ./scripts/smoke --config
config smoke: user/project/root/digest/approve/deny/revoke/disabled/reload/future preservation; versioned add/replace/remove/conflict/no-op/missing-project/empty-document passed; no extension executed
smoke: pass (exit 0)
01-store configuration smoke passed in committed external worktree; config bytes/SHA restored; worktree clean
```

configの元bytes/復元SHA256は共に`92347911751e323885a7b0bab2dc8e9c46150cd0847d51108dddf620907059e2`。18本の設定を一時的に子scope1本へ差し替え、finallyでbytesを厳密復元した。外部worktreeは同commitでclean。詳細はexternal-env.json。

## 未検証の穴（skip / 環境不足）
- 子01は保存producerのみ。screen/Registry target binding/Host queue/有界operation journal/HTTP認証・body limit/実Rust・Node peer/通常server restart/画面・server停止との結合は02-api/親統合testで閉じる。
- Vue登録editor/package/業務serviceは本parentの対象外で後続。既存Vue regression40本/全18smokeは親で一度実施。
- 現在GNU Linux backendのみ実OSで確認。非GNUの新規child/CreateOnly拒否分岐はcurrent hostで実行していない。他OS/backendと正式PSS/CPU/latencyは親native-sodashitsuの後続T11へ残す。
- 無協調な同OS利用者が既存fileの最終検査後にrenameする完全CAS、OS sandbox、fsync durabilityは保証対象外。新規空.soda初期化は後のfile失敗でも残る場合がある。
