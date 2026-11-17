# テスト結果: current work inspection Vue

## T1
- strict DTO/readonly owner/native Client HTTPの53 unique pass（t1-initial.log）、中央Clientへ手を入れたため既存Vue全体411 unique pass（t1-web-related.log、同じ53は重複加算しない）。型検査pass。unitのtransport/socket/catalogueは明示fixtureで、actual auth/API/served DOMの受入証明とはしない。actual serviceは02-runtime済み、UI結合はT2/T3/親へ残す。
- t1-negative.log:14 variants/13 logical policies（expiry timerと最終採用は1expiry policy）、actual Vitest transform/実行/named assertion failures、全source exact bytes/SHA復元。catalogue/workspace識別、source provenance、Unicode scalar metadata、unique IDs、partial診断、actual text SHA、one actual request、current intent/PJ ABA、manual project refresh、expiry lifecycle、HTTP response correlation、readonly failure分類、connection epoch最終照合。tool timeout/transform errorを負対照へ加算しない。
- 解決前に待つ実promiseはgateしてlatest一件だけを保持。close/disposeでも実settlementまで所有し、kind/refresh/本文/資料/戻る、全publicationのABA/無関係更新、通常接続復帰/期限での非再送、本文hash/版/ID相関、finite UTF8 streamed response/errorとreader cancel、content type/status/declared byte limit/duplicate JSONの拒否を検証。NUL/未対surrogate/不正shapeは救済しない。
- coding unplanned_lookups=1（unitの配置アンカー訂正、decisions D1）。T2 dialog/App、T3 served browser/恒久smoke、cross/fresh final/親結合/他OS/正式性能は未実施。

- mutation全復元後53 uniqueもpass（t1-positive.log）、型検査pass（t1-typecheck.log）。全Vue411にはこの53を含む。UI/browser自体はまだ実装・受入前。

## T2（実装・検証中）
- production Vue buildと完了したRust release再build後のactual browser初回は1 pass/2 fail（t2-browser-initial.log）。textarea.value/実clipboardはブラウザの通常のCRLF→LF表現となり、原文CRLFとのbyte一致を求めるtest仮定が誤りだった。productに変換/互換コードを追加せず、実ブラウザが受け取ったHTTP本文/hashはCRLF原文と照合し、DOM/clipboardの表示期待をLFに訂正。unitではraw本文/hashを改変しないことを検証済み。rawログと失敗画面の直接観測で確認した。

- t2-browser-refined.logは2 pass/1 fail。Playwright selectOptionは元の検索inputからfocusを移さず、候補応答もfocusを奪っていなかった。種別selectが最初からfocusされるというtest仮定を修正し、Tabでselectへ移動してから選択し、応答後もそこに残ることを検査する。製品へ結果到着時のfocus移動は追加しない。

- T2のactual served基本3ケースpass（t2-browser-positive.log）。実private初回processからactualsession/PJ設定/metadata/rule/skill/resource/back/kind、script非評価、plain readonly本文、raw HTTP CRLFと実SHA、DOMと実clipboard、native keyboard/IME/Escape/close focus、modal中の実PTY browser frames非増加、PJ未設定の案内だけ/無HTTPを確認。新harnessは初回からprivate HOME/config/engine/PATH/cwd/state/PJ/ports、system admin実在時は走査前fail。
- t2-negative.log:2 logical policies/2 variants。readonly指定とheading focusabilityをそれぞれ一箇所外し、実production Vue build→完了したRust release再build→actual browserのnamed DOM assertion failureを確認。sourceと全web/distをexact bytes/SHA復元。raw個別browserログもt2-negative-*-browser.logに保持。tool/server起動timeoutやcompile failureは負対照へ加算していない。復元後normal Vue build/完了したRust release再build/actual browser基本3件もpass（t2-build-restored.log/t2-server-build-restored.log/t2-browser-restored.log）。

## T3（検証中）
- actual追加browser9ケースpass（t3-browser-initial.log）：partial/changedとmanual refresh、実応答遅延のkind/close/別dialog focus、無関係Source publicationでmetadata/body/query/clipboard/PTY維持、実PJ ABA/解除、actual logout→login、実native WS接続の更新、browser clockで期限切れ（接続ready維持/非再送）、全keyboard resource/back/close。fake GUI/WS grantを作らず、PJ変更の前提はbrowser受信のactual welcome IDから実APIを使い、次のUI操作はDOM反映を待つ。
- 追加focus/layout初回は1 pass/1 test timeout（t3-browser-focus-layout.log）。狭い390pxで1024文字metadata/bodyの幅はpass。hidden openerのfallback focus自体はpassし、末尾のgetByRoleが自分で非表示にした元ボタンを探索し続けたtest誤り。元elementの同定はCSS locatorで保持するよう訂正する。timeoutは負対照へ加算しない。

- T3負対照初回のSource通知除去はactual web/Rust rebuild後のnamed DOM failure。phase通知除去は更新buttonが無効のままで、click actionがtest timeoutとなった（t3-negative-initial.log/t3-negative-phase-action-timeout.log）。このtimeoutは有効負対照へ数えない。操作前に「接続readyなら更新が有効」をDOMから明示assertするようtestを補強し、normal状態のpassから確認し直す。本体source/assetsは全exact復元済み。

- T3改良後の3 policy/3 variantsは全てactual Vue build→完了Rust release再build→named DOM assertion failure、全source/assets exact bytes/SHA復元（t3-negative.logと各個別browser.log）。Source state consumerのcallback一箇所からwork.observe/syncWorkを外すとstale表示が失われ、phase consumerのsyncWorkを外すとready復帰後の更新が無効、focus fallbackを外すとhidden opener後の現在操作へ戻れない。最初のphase click timeoutをこれらへ重複計上しない。
- 全復元後のnormal Vue build/typecheck・完了Rust release buildとactual全14browser pass（t3-*-restored.log）。既存files-ui15/端末関連4もpass（t3-related-files.log/t3-related-terminal.log）。関連browserのworkerもprivate HOME/TMPDIR/PATH、既知toolcacheだけ明示した環境で実行。中央Appへの変更後の全Vue411 unit pass（t3-web-related.log）。計444 unique（411unit+14新browser+19関連browser）、同じケースの初回/復元/再試験を重複加算しない。frontend負対照合計18 policies/19 variants、全復元済み。
- docs/work-inspection.md/README導線と恒久--work-inspectionにVue unit/build→Rust embed再build→actual browserを追加。全task/cross、committed外部target恒久smoke/fresh finalと親横断の受入は次に実施する。他OS/正式性能・上位残機能は未完了。

## 最終検証と受け入れ基準（UI slice）
- 重複除外551 unique pass：Vue unit411、新しいserved browser14、関連files browser15/端末browser4、外部smokeで実行した依存Core47/runtime44/関連file Core16。private binary smokeもpass。同じ53 unit/14 browserの初回・復元・external反復を重複加算しない。skip0、typecheck/production build/実Rust embed build/sh syntax pass。
- UI負対照は18 logical policies/19 variants。T1=13/14、T2=2/2、T3=3/3、全exact復元。初回phase actionのtest timeoutは不計上。Source consumerはstate callback一箇所のwork.observe/syncWorkの両接点を外す一つのpublication policyとして数え、個別の冗長性まで証明したとはしない。
- AC1: UI範囲pass — actual current session/PJ APIとserved consumer、PJ往復/解除/失効/切断の古い結果非採用。FS実体とglobal sourceの子横断受入は親へ。
- AC3: UI範囲pass — Codex/Claudeと規約/metadata/SKILL/相対資料/back、原文hash、固定partial/changed、script非評価、読取専用/コピー。
- AC4: UI範囲pass — 有界HTTP・one actual promise/最新intent・close/dispose/expiry・実browser非再送、既存PTY/browser frames/clipboard保持。実server IO lease/stopは02-runtimeのactual試験に依拠し、UI mockを代用しない。
- AC5: UI範囲pass — strict DTO/JSON/source/ID/hash/correlation/固定error、現在のセッションだけ、互換reader/任意host root/架空grant無し。
- AC6/AC-I1〜I5: UI範囲pass — native dialogのopen/close/PJ未設定/選択/resource/back/検索/種別/manual refresh、全keyboard/IME/Escape/実clipboard、open/closeの現在focus復帰/hidden opener fallback/late非奪取、390pxと長いmetadata、modalのPTY/input/paste/wheel隔離。実Root/Source/HTTP/served consumerの親横断受入は親へ残す。
- AC7: coding/test範囲pass — taskchecks/cross各0、実negative/source-assets復元、committed独立targetの恒久smoke。fresh final R1もCHECK ok/FINDINGS 0で通過。
- AC2の探索/FS/metadata安全性は01-coreと02-runtimeの範囲。このUI sliceは候補を実CLIの有効/起動許可と断定しない。全Rust化や上位残機能の完了とはしない。

## 起動確認（smoke）
committed HEAD `bc0824f521cdc59cc541651fe0f47c315894bf74`、外部worktree `/tmp/soda-native-live-external-omw5fkrr/worktree` / 独立release target。恒久--work-inspectionはCore47/auth3/bridge3/runtime28/HTTP10/Vue53/served browser14=158 uniqueとactual binary、関連file Core16を加え計174 unique pass。private HOME/TMPDIR/PATH/config/PJ/state/port、toolcacheのみ明示。外部でweb build完了→Rust embed再build完了→served DOMを確認し、tracked cleanも確認。

rootの27本configをこのsliceの外部2本に一時変更してaidev smokeを実行後、exact bytes/SHA `0bfcfe84e0adb6292d7235a70a8eab557dfdd439d5c0900e813e346a41b3e8d3` に復元。環境/HEAD/hashはexternal-ui-env.json、private rawは/tmpのmode600で保管。下記はbearer/capability形式だけを伏せた出力（external-ui-smoke.log）。

```text
smoke: 20261117-native-work-inspection/03-ui
note: 起動確認は work 全体の性質なので、記録は親 20261117-native-work-inspection に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --work-inspection

running 46 tests
..............................................
test result: ok. 46 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.81s


running 1 test
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s


running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 333 filtered out; finished in 0.00s


running 3 tests
...
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 333 filtered out; finished in 0.01s


running 28 tests
............................
test result: ok. 28 passed; 0 failed; 0 ignored; 0 measured; 308 filtered out; finished in 0.54s


running 10 tests
..........
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 326 filtered out; finished in 0.10s


 RUN  v5.0.1 /tmp/soda-native-live-external-omw5fkrr/worktree/web

 ✓ tests/work-inspection.test.ts (11 tests) 82ms
 ✓ tests/work-transport.test.ts (20 tests) 70ms
 ✓ tests/work-client.test.ts (22 tests) 489ms

 Test Files  3 passed (3)
      Tests  53 passed (53)
   Start at  05:29:42
   Duration  1.01s (transform 61%, tests 34%, import 4%)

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
✓ built in 1.61s
native work inspection process smoke passed: actual session/WS PJ, fixed private sources, metadata/read/resource, fixed errors, normal restart, fresh IDs and joined shutdown

Running 14 tests using 1 worker

(node:3938664) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/14] tests/work-inspection-integration.spec.ts:7:1 › partial invalid metadata is fixed diagnostic text and changed bytes require explicit refresh
[2/14] tests/work-inspection-integration.spec.ts:15:1 › delayed actual inspect cannot overwrite a newer kind or steal its current select focus
[3/14] tests/work-inspection-integration.spec.ts:19:1 › late actual read after close never reopens the tool or moves focus from another dialog input
[4/14] tests/work-inspection-integration.spec.ts:23:1 › unrelated actual publication preserves the snapshot input focus clipboard and running terminal
[5/14] tests/work-inspection-integration.spec.ts:28:1 › actual project ABA and removal reject an old delayed read without automatically inspecting a new project
[6/14] tests/work-inspection-integration.spec.ts:34:1 › actual session logout closes the tool and late read cannot revive it after login
[7/14] tests/work-inspection-integration.spec.ts:38:1 › real websocket reconnection invalidates the visible snapshot and needs an explicit inspect
[8/14] tests/work-inspection-integration.spec.ts:43:1 › visible snapshot expiry marks it stale without polling or replay while connection stays ready
[9/14] tests/work-inspection-integration.spec.ts:46:1 › keyboard alone reads a literal resource and returns to the candidate list and current opener
[10/14] tests/work-inspection-integration.spec.ts:49:1 › close restores a visible current action when the original opener is hidden
[11/14] tests/work-inspection-integration.spec.ts:52:1 › narrow viewport keeps long candidate metadata and readonly body within the dialog width
[12/14] tests/work-inspection-ui.spec.ts:5:1 › actual served readonly work dialog selects rule skill literal resource and kind without evaluating text
[13/14] tests/work-inspection-ui.spec.ts:15:1 › unset project shows only the configuration guide and close without inspecting cwd
[14/14] tests/work-inspection-ui.spec.ts:18:1 › keyboard focus copy IME and modal input stay within the work dialog and never enter the PTY
  14 passed (26.4s)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && /home/asaomaro/.cargo/bin/cargo test --release --locked -p sodashitsu-workspace-files --lib
    Finished `release` profile [optimized] target(s) in 0.05s
     Running unittests src/lib.rs (target/release/build/sodashitsu-workspace-files/2bbac72e2f442783/out/[fixture-secret-redacted])

running 16 tests
test fs::tests::stable_read_keeps_bom_crlf_empty_text_and_original_metadata ... ok
test fs::tests::root_replacement_invalidates_read_list_and_search ... ok
test fs::tests::configured_git_root_and_relative_directory_links_are_rejected ... ok
test fs::tests::elapsed_soft_cutoff_returns_verified_partial_results ... ok
test fs::tests::metadata_scan_stops_at_soft_cutoff_before_spending_verification_budget ... ok
test fs::tests::literal_name_and_text_search_obey_case_line_and_utf8_snippet ... ok
test fs::tests::listing_reports_skips_and_orders_native_literal_entries ... ok
test fs::write::tests::actual_replace_preserves_mode_and_reports_real_effect ... ok
test fs::write::tests::current_predicate_rejection_preserves_original_bytes_and_mode ... ok
test fs::tests::read_rejects_invalid_utf8_nul_excess_bytes_links_and_fifo ... ok
test fs::write::tests::special_mode_is_readable_but_never_a_writable_ticket ... ok
test fs::write::tests::external_content_change_and_same_content_inode_replacement_never_overwrite ... ok
test fs::write::tests::final_file_recheck_rejects_a_change_after_temp_preparation ... ok
test fs::write::tests::cleanup_failure_is_not_confused_with_absent_replacement ... ok
test fs::tests::text_search_skips_binary_large_dependency_and_management_entries ... ok
test fs::tests::[fixture-secret-redacted] ... ok

test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

smoke: pass (exit 0, 2 本)
```

## 失敗の証跡
raw/sanitized出力を各t1/t2/t3 logへ保持し、要約だけに置換していない。T2のtextarea/clipboard CRLF・selectOption focus仮定、T3のhidden role locator timeoutとphase action timeoutは各段落の通りで、製品の救済処理や有効negativeへの計上は無し。最終negativeは全てactual named assertion failure。smoke/test正式ラウンドでは未解決failure無し。

## 未検証の穴（skip / 環境不足）
自動test skip0。親familyの追加cross-slice/root実体/global規約と全子統合reviewは親へ。operator/agent起動・machine/SSH・メモ/会話転送・CLI/TUI/desktop/残移行・他OS正式受入・正式資源比較/配布更新は未完了。system Codex admin実在環境のprivate process/browser fixtureは走査前fail（現在は不在で実施済）、private adminはactual HTTP fixtureで検証済み。実資格情報/実HOME/稼働server/PTY/元repo/固定参照は変更・走査しない。

- 集計表の訂正: 外部smokeのRust生出力は46+1+3+3+28+10+16=107、Vue unit53、browser14なので174 unique。service/UIだけは158で、関連file16を加えて174。以前の172/156は算術誤りで、raw log/合否/重複除外551/製品コード/負対照は不変更。doc-only再reviewで確認する。
