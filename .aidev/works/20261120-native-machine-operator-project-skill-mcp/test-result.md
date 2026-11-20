# 検証 — 固定Bの規約とスキル

## T1

既存スキャナのRust47件とdoc test1件、固定範囲の本文・リンク・置換を直接観測する追加確認が通過。固定範囲を通常の祖先探索へ戻すと、親技能が候補に混ざり次の失敗になった。復元後cmpで一致を確認した。

```text
   Compiling sodashitsu-work-inspection v0.1.0 (/workspaces/sodashiitsu-rust/crates/work-inspection)
warning: function `fixed_project` is never used
   --> crates/work-inspection/src/sources.rs:195:15
    |
195 | pub(crate) fn fixed_project(project: &ProjectSpec, kind: Kind) -> Result<Plans> {
    |               ^^^^^^^^^^^^^
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

warning: `sodashitsu-work-inspection` (lib test) generated 1 warning
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.40s
     Running unittests src/lib.rs (target/debug/build/sodashitsu-work-inspection/64e090a5a8f3309f/out/sodashitsu_work_inspection-64e090a5a8f3309f)

running 1 test
test catalogue::tests::fixed_project_excludes_parent_and_configured_sources_without_changing_normal_discovery ... FAILED

failures:

---- catalogue::tests::fixed_project_excludes_parent_and_configured_sources_without_changing_normal_discovery stdout ----

thread 'tokio-rt-worker' (2367156) panicked at crates/work-inspection/src/catalogue/tests.rs:753:13:
fixed project has exactly one skill
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread 'catalogue::tests::fixed_project_excludes_parent_and_configured_sources_without_changing_normal_discovery' (2367155) panicked at crates/work-inspection/src/catalogue/tests.rs:61:18:
owned operation: Finished(Err)


failures:
    catalogue::tests::fixed_project_excludes_parent_and_configured_sources_without_changing_normal_discovery

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 46 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p sodashitsu-work-inspection --lib`
```
