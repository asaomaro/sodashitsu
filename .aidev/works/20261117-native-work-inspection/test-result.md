# 統合テスト結果: current PJの規約・スキル参照

## 子の受入と親で追加したもの
01-core/02-runtime/03-uiは全てreview承認済み、parent/全子のstrict verify OK。子の既存回帰を理由なく全再実行せず、親では実Root/Source/revision/current API/served Vueの結合を追加する。

- `work-inspection-family.spec.ts`:2 unique actual private browser pass（parent-browser-initial.log）、typecheck pass（parent-typecheck.log）。
- global user SKILL本文を読み、Sourceのpath/revisionを変えずPJ directoryだけを実rename/再作成すると旧readをwork_changedで拒否。actual Source revision同値と同じworkspace UUID/PJ文字列/実PTY runを確認し、manual refreshの新catalogueで同じglobal本文を読める。
- 明示CODEX_HOME rootが無い時にcatalogueを得て、後からrootと規約を実作成すると、SKILL本体が不変でも旧readを拒否。refreshで新engine規約を読み、後のAGENTS.override.md出現でも同じ検査→manual refresh→actual優先本文を確認。初回移行・旧互換・暗黙fallback無し。
- PJ変更前提のactual GUI connectionはブラウザ受信のnative welcomeだけ、sessionはprivate serverの実login。画面の合否はDOM/ブラウザの要求・応答/focus/実clipboard/送受信framesで観測。任意root/grantを捏造しない。

## 合格件数と負対照
子と親の重複除外合計845 unique = Core47+関連file16+server lib336+Vue411+新機能browser16+関連files/端末browser19。依存の同じtestsを重複加算せず、子で確認済みの既存回帰の記録を含む集計。親で845全部を再実行した意味ではない。今回追加は2件、正式committed外部smokeは後述へ追記する。

有効負対照はCore29 policies/30 variants、runtime25/32、UI18/19でfamily計72 policies/81 variants。各actual build/実行/named assertion failure/exact bytes+SHA復元を子の生logへ保持。T3 phase action timeout等の試験補強前・test仮定誤り・compile errorは有効negativeへ加算しない。親追加は子で負対照を確認したroot/priority guardの実全結合を検査し、新しい別guardの負対照を装わない。

## 受け入れ基準の結合確認
| AC | 確認した結合 |
|---|---|
| AC1 | actual auth/current PJ/owner/Source epochとUI latest。親でlogical PJ/revisionが同じでもphysical差替えをglobal readに適用 |
| AC2 | Coreのfixed sources/metadata/YAML/path/link/UTF8/byte/depth、runtime私有root注入/有限保持、UI partial/source。親で明示missing engineと優先規約の後出現 |
| AC3 | Codex/Claude/規約/skill/resource/hash/plain text。親で旧確認の拒否→明示更新→実engine/override本文を確認 |
| AC4 | Core/IO owner/finite records・queue・deadline/TTL・cancel/actual settlement/lease/stopとUI one actual promise/非再送、既存PTYの継続 |
| AC5 | strict current DTO/auth先行/固定error/no secret、同runtime/owner/PJ、mutations exact復元、旧reader/互換wire/架空grant無し |
| AC6 | actual FS→session/PJ API→served Vueの選択/本文/資料/back/manual更新。親でglobal root/physical PJ/rule priorityまで全層を結線 |
| AC7 | 各重要taskcheck/cross/fresh final・actual negatives、committed独立targetの恒久smoke。親cross R1は0、親fresh final R1も0で通過 |
| AC-I1 | native open/close、PJ未設定の案内だけ、実要求を送らない |
| AC-I2 | kind/refresh/item/resource/backとpartial/changed/manual refresh、late/close/PJ ABA/logout/復帰で古い結果を採用しない |
| AC-I3 | Tab/Shift+Tab/Enterで本文/資料/back/close、IME中Escape非閉鎖、実clipboard、readonly本文 |
| AC-I4 | open/closeのfocus、hidden openerの現在操作へのfallback、遅延/別dialog/種別/無関係publicationで非奪取、390pxと長いmetadata |
| AC-I5 | modal中のkey/paste/wheelをPTYへ漏らさず、既存input/terminal widget/run/clipboardを維持、閉鎖後に再送しない |

## 親ラウンドの失敗の証跡
このラウンドでは失敗が発生していない。子の仮定失敗/修正前/負対照は各子test-result/logに記録済み。UI外部smokeの旧172/156は算術誤りで、Rust107+Vue53+browser14=174（service/UI158+関連file16）へdoc-only独立再reviewで訂正。raw合否と重複除外551は不変更。

## 起動確認（smoke）
committed HEAD `189732d6f68b3700b013c3b2428a16dabc9ba706`、作業フォルダ外 `/tmp/soda-native-live-external-omw5fkrr/worktree` の独立release target。Core47/auth3/bridge3/runtime28/HTTP10/Vue53/served browser16=160とactual binary、関連file Core16で176 unique pass。rawからRust passed内訳46+1+3+3+28+10+16=107、Vue53、browser16を機械集計して176と確認。skip0、web build完了→Rust embed再build完了→actual served UIを実行し、external tracked cleanも確認。

private HOME/TMPDIR/PATH/config/PJ/state/portと既知toolcacheだけで実行。rootの27本configを外部2本へ一時変更してaidev smoke後、exact bytes/SHA `0bfcfe84e0adb6292d7235a70a8eab557dfdd439d5c0900e813e346a41b3e8d3` に復元。環境/HEAD/hashはexternal-family-env.json、private rawは/tmp mode600、下記はbearer/capability形式だけを伏せたexternal-family-smoke.log。

```text
smoke: 20261117-native-work-inspection
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --work-inspection

running 46 tests
..............................................
test result: ok. 46 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.76s


running 1 test
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s


running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 333 filtered out; finished in 0.00s


running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 333 filtered out; finished in 0.01s


running 28 tests
............................
test result: ok. 28 passed; 0 failed; 0 ignored; 0 measured; 308 filtered out; finished in 0.50s


running 10 tests
..........
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 326 filtered out; finished in 0.11s


 RUN  v5.0.1 /tmp/soda-native-live-external-omw5fkrr/worktree/web

 ✓ tests/work-transport.test.ts (20 tests) 72ms
 ✓ tests/work-inspection.test.ts (11 tests) 106ms
 ✓ tests/work-client.test.ts (22 tests) 492ms

 Test Files  3 passed (3)
      Tests  53 passed (53)
   Start at  05:45:36
   Duration  772ms (tests 57%, transform 35%, import 8%, worker 1%)

$ vue-tsc --noEmit && vite build && node scripts/build-display.mjs
vite v8.3.0 building client environment for production...
transforming...
✓ 75 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html        0.38 kB │ gzip:   0.27 kB
dist/assets/app.css   22.50 kB │ gzip:   5.29 kB
dist/assets/app.js   656.08 kB │ gzip: 184.27 kB

[plugin builtin:vite-reporter] 
(!) Some chunks are larger than 500 kB after minification. Consider:
- Using dynamic import() to code-split the application
- Use build.rolldownOptions.output.codeSplitting to improve chunking: https://rolldown.rs/reference/OutputOptions.codeSplitting
- Adjust chunk size limit for this warning via build.chunkSizeWarningLimit.
✓ built in 806ms
native work inspection process smoke passed: actual session/WS PJ, fixed private sources, metadata/read/resource, fixed errors, normal restart, fresh IDs and joined shutdown

Running 16 tests using 1 worker

(node:3994801) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/16] tests/work-inspection-family.spec.ts:8:1 › family global body stays bound to the physical PJ even when Source path and revision do not change
[2/16] tests/work-inspection-family.spec.ts:19:1 › family later explicit engine root and rule priority invalidate old skill reads and manual refresh observes actual rules
[3/16] tests/work-inspection-integration.spec.ts:7:1 › partial invalid metadata is fixed diagnostic text and changed bytes require explicit refresh
[4/16] tests/work-inspection-integration.spec.ts:15:1 › delayed actual inspect cannot overwrite a newer kind or steal its current select focus
[5/16] tests/work-inspection-integration.spec.ts:19:1 › late actual read after close never reopens the tool or moves focus from another dialog input
[6/16] tests/work-inspection-integration.spec.ts:23:1 › unrelated actual publication preserves the snapshot input focus clipboard and running terminal
[7/16] tests/work-inspection-integration.spec.ts:28:1 › actual project ABA and removal reject an old delayed read without automatically inspecting a new project
[8/16] tests/work-inspection-integration.spec.ts:34:1 › actual session logout closes the tool and late read cannot revive it after login
[9/16] tests/work-inspection-integration.spec.ts:38:1 › real websocket reconnection invalidates the visible snapshot and needs an explicit inspect
[10/16] tests/work-inspection-integration.spec.ts:43:1 › visible snapshot expiry marks it stale without polling or replay while connection stays ready
[11/16] tests/work-inspection-integration.spec.ts:46:1 › keyboard alone reads a literal resource and returns to the candidate list and current opener
[12/16] tests/work-inspection-integration.spec.ts:49:1 › close restores a visible current action when the original opener is hidden
[13/16] tests/work-inspection-integration.spec.ts:52:1 › narrow viewport keeps long candidate metadata and readonly body within the dialog width
[14/16] tests/work-inspection-ui.spec.ts:5:1 › actual served readonly work dialog selects rule skill literal resource and kind without evaluating text
[15/16] tests/work-inspection-ui.spec.ts:15:1 › unset project shows only the configuration guide and close without inspecting cwd
[16/16] tests/work-inspection-ui.spec.ts:18:1 › keyboard focus copy IME and modal input stay within the work dialog and never enter the PTY
  16 passed (30.3s)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-workspace-files --lib
    Finished `release` profile [optimized] target(s) in 0.07s
     Running unittests src/lib.rs (target/release/build/sodashitsu-workspace-files/2bbac72e2f442783/out/[fixture-secret-redacted])

running 16 tests
test fs::tests::elapsed_soft_cutoff_returns_verified_partial_results ... ok
test fs::tests::configured_git_root_and_relative_directory_links_are_rejected ... ok
test fs::tests::metadata_scan_stops_at_soft_cutoff_before_spending_verification_budget ... ok
test fs::tests::read_rejects_invalid_utf8_nul_excess_bytes_links_and_fifo ... ok
test fs::tests::stable_read_keeps_bom_crlf_empty_text_and_original_metadata ... ok
test fs::tests::listing_reports_skips_and_orders_native_literal_entries ... ok
test fs::tests::literal_name_and_text_search_obey_case_line_and_utf8_snippet ... ok
test fs::write::tests::actual_replace_preserves_mode_and_reports_real_effect ... ok
test fs::tests::root_replacement_invalidates_read_list_and_search ... ok
test fs::tests::text_search_skips_binary_large_dependency_and_management_entries ... ok
test fs::write::tests::final_file_recheck_rejects_a_change_after_temp_preparation ... ok
test fs::write::tests::cleanup_failure_is_not_confused_with_absent_replacement ... ok
test fs::write::tests::special_mode_is_readable_but_never_a_writable_ticket ... ok
test fs::write::tests::external_content_change_and_same_content_inode_replacement_never_overwrite ... ok
test fs::write::tests::current_predicate_rejection_preserves_original_bytes_and_mode ... ok
test fs::tests::[fixture-secret-redacted] ... ok

test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

smoke: pass (exit 0, 2 本)
```

## 未検証の穴
operator/agent起動/操作、machine/SSH、メモ/会話転送、CLI/TUI/desktopと残Vue、Git/agent/hook/fork/usage/ask/schedule/remote desktop等の上位残機能、他OS正式受入/正式資源比較/配布更新は未完了。本familyだけでT7/T8や全Rust化を完了扱いにしない。system admin実在環境のprivate process/browserは走査前fail、private admin単独HTTPは子で受入。実HOME/実資格情報/稼働server/PTY/元repo/固定参照は変更しない。
