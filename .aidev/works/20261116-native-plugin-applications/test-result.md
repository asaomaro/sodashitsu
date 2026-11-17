# 統合テスト結果: native apps family

## 親D4: 受付後HTTP失敗の効果分類
actual runtime control.rs:84/semantic.rs:135はqueue受付後にCallerGrantを再検査するJournal.getを呼ぶため、HTTP4xxだけから未実行とは言えない。05 ownerは試行後unknownだが、04 CLIは明示4xxをnoneとする。このproducer→consumer不整合を既存CLI HTTP契約の期待値を現在の保証へ更新して再現した。literal HTTP peerはconsumer検証であり、actual native権限を偽造した成功fixtureではない。

## 失敗の証跡
```
$ cargo test --locked -p sodactl --test plugin_operations post_attempt_http_failure
   Compiling sodactl v0.1.0 (/workspaces/sodashiitsu-rust/crates/sodactl)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 1.44s
     Running tests/plugin_operations.rs (target/debug/build/sodactl/dbfbdfe6868048d7/out/plugin_operations-dbfbdfe6868048d7)

running 1 test
test post_attempt_http_failure_keeps_id_unknown_effect_and_never_echoes_author_or_headers ... FAILED

failures:

---- post_attempt_http_failure_keeps_id_unknown_effect_and_never_echoes_author_or_headers stdout ----

thread 'post_attempt_http_failure_keeps_id_unknown_effect_and_never_echoes_author_or_headers' (478369) panicked at crates/sodactl/tests/plugin_operations.rs:134:5:
assertion `left == right` failed
  left: String("none")
 right: "unknown"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    post_attempt_http_failure_keeps_id_unknown_effect_and_never_echoes_author_or_headers

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 11 filtered out; finished in 0.11s

error: test failed, to rerun pass `-p sodactl --test plugin_operations`
```

この失敗を理由として04 codingへ正式差し戻し、修正・negative・再test/reviewを経て親統合を再開する。家族全23smoke/全12ACは未受入。

## 全恒久smoke R1: SDK配布fixtureの欠落
独立worktree @90e7b06で23入口を起動し、1〜15はGO、16 extensionsのpackaged SDK2ケースがtimeoutでNO-GO、17〜23は未実行。src/index.mjsが新しいapp.mjsをexport/importするが、extension_packages.rs::bundleのNode SDK同梱リストにapp.mjsがない。配布fixtureだけを現在SDKへ更新し、本体fallbackや互換処理で隠さない。

```
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --extensions

running 7 tests
.......
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.30s


running 2 tests
actual_packaged_rust_and_node_user_code_requires_enable_and_rechecks_restart_and_startup --- FAILED
actual_packaged_project_code_obeys_current_screen_approval_update_and_revocation --- FAILED

failures:

---- actual_packaged_rust_and_node_user_code_requires_enable_and_rechecks_restart_and_startup stdout ----

thread 'actual_packaged_rust_and_node_user_code_requires_enable_and_rechecks_restart_and_startup' (531783) panicked at crates/server/tests/extension_packages.rs:163:6:
called `Result::unwrap()` on an `Err` value: Elapsed(())
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

---- actual_packaged_project_code_obeys_current_screen_approval_update_and_revocation stdout ----

thread 'actual_packaged_project_code_obeys_current_screen_approval_update_and_revocation' (531782) panicked at crates/server/tests/extension_packages.rs:163:6:
called `Result::unwrap()` on an `Err` value: Elapsed(())


failures:
    actual_packaged_project_code_obeys_current_screen_approval_update_and_revocation
    actual_packaged_rust_and_node_user_code_requires_enable_and_rechecks_restart_and_startup

test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.18s

error: test failed, to rerun pass `-p sodashitsu-server --test extension_packages`
smoke: fail (exit 101, 23 本)
```

04のSDK producer/配布consumer結合へ正式差し戻し、修正/実起動再確認/独立再review後、最初の15件を無理由に繰り返さずextensions以降の恒久入口を再開する。全23設定はfinally exact復元・外部tracked clean（full-external-env.json）。

## AC-I4追加: 遅い実state通知が新しいfocusを奪う
全恒久23は1〜15＋再開16〜23でGO（resume-external-smoke.log）。追加のactual Node SDK/native/API/served App試験では実state_changedだけを一時保留し、受付済みapp閉鎖後に利用者が元タブへfocusを移してから元の実frameを配信する。新しい端末が描画完了してもタブfocusを保つ期待が失敗した。DOM/実ブラウザframeを観測し、別WSの受信で成功としない。

```
$ pnpm --dir web exec playwright test apps-ui.spec.ts --grep "served App opens"

Running 1 test using 1 worker

(node:609859) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/apps-ui.spec.ts:75:1 › served App opens a real Node app without a PTY and routes closure through the guarded config owner
  1) tests/apps-ui.spec.ts:75:1 › served App opens a real Node app without a PTY and routes closure through the guarded config owner 

    Error: expect(locator).toBeFocused() failed

    Locator:  getByRole('tab').first()
    Expected: focused
    Received: inactive
    Timeout:  8000ms

    Call log:
      - Expect "toBeFocused" getByRole('tab').first() with timeout 8000ms
      - waiting for getByRole('tab').first()
        20 × locator resolved to <button role="tab" tabindex="0" type="button" aria-selected="true" id="tab-34d39687-4c35-4cdb-96e8-c873dc2ae5ff" aria-controls="panel-34d39687-4c35-4cdb-96e8-c873dc2ae5ff">…</button>
           - unexpected value "inactive"


      89 |  await app.frameLocator('iframe').getByRole('button',{name:'増やす',exact:true}).click();await expect(app.frameLocator('iframe').getByText('SDK app count 1',{exact:true})).toBeVisible();expect(wire.bytes().length).toBe(before);
      90 |  holdCloseState=true;await app.getByRole('button',{name:'アプリを閉じる',exact:true}).click();await expect(page.getByRole('dialog',{name:'ペインを閉じますか？',exact:true})).toBeVisible();await page.getByRole('dialog',{name:'ペインを閉じますか？',exact:true}).getByRole('button',{name:'終了して閉じる',exact:true}).click();await expect.poll(()=>heldState.length).toBeGreaterThan(0);await expect(page.getByRole('dialog',{name:'ペインを閉じますか？',exact:true})).not.toBeVisible();await page.getByRole('tab').first().focus();
    > 91 |  holdCloseState=false;for(const release of heldState.splice(0))release();await expect(page.getByRole('tab')).toHaveCount(1);await expect(page.locator('.terminal-host')).toHaveAttribute('aria-busy','false');await expect(page.getByRole('tab').first()).toBeFocused();expect(requests.filter(p=>p==='/api/v1/apps/change')).toHaveLength(4);
         |                                                                                                                                                                                                                                                           ^
      92 | });
      93 |
      94 | test('composed narrow app selects the mobile face before any body read and never mounts duplicate generic surfaces',async({page,soda})=>{
        at /workspaces/sodashiitsu-rust/web/tests/apps-ui.spec.ts:91:251

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/apps-ui-served-App-opens-a-f9296-gh-the-guarded-config-owner/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/apps-ui-served-App-opens-a-f9296-gh-the-guarded-config-owner/error-context.md


  1 failed
    tests/apps-ui.spec.ts:75:1 › served App opens a real Node app without a PTY and routes closure through the guarded config owner 
```

App.vue watch(items)が削除された選択の補修でchoose(next,true,false)を無条件に呼び、遅いSource更新時の現focusを区別しない。05 codingへ正式差し戻す。修正対象はこの新しいguarded app/view閉鎖時のfocus所有に限定し、terminal購読/選択の補修は維持する。

## 最終の実行範囲と合否

子単独のtest/reviewは01〜05がすべて承認済み。親はSDK/Domain/Hub/Source/Broker/Authority/HTTP/CLI/Vueの結合だけを受け入れる。Runnerの固有親browserは117＋実Rust/Node matrix2＝119 passed / 0 unresolved failed / 0 runner skipped。上流のunit、別Node版、同じcaseの再実行をこの119へ加算しない。各子の件数も家族の合計として足し上げない。

| 恒久入口 | 最終合否・実行head | 根拠 |
| --- | --- | --- |
| 1〜15 auth/session/frames/lines/streams/json/rpc/state/registration/trust/config/controller/launch/terminal/server | GO @90e7b06 | full-external-smoke.log。初回は16で停止したので23一括成功とは扱わない |
| 16 extensions | GO @c2b1da3 | resume-external-smoke.log。SDK同梱fixture修正後 |
| 17 web | GO @3300326、117unique | 05-ui/parent-focus-external-smoke.log。async拒否理由/遅いapp閉鎖focusも含む現在の配信assets |
| 18〜22 topology/sdk/node-sdk/package-format/display | GO @c2b1da3 | resume-external-smoke.log。productは以後不変更 |
| 23 apps | GO @c2b1da3。変わったVueでactual2 matrixも再GO @3300326 | resume-external-smoke.log、05-ui/parent-focus-external-smoke.log。Rust36/実runtime52/SDK stdio2/TLS1は不変更で前回GOを再利用 |

独立worktreeは常にcommitted snapshot、Cargo targetはmain作業の外。full/resume/05 focus修正すべてで恒久23configをfinallyでexact bytes/SHA739fb1a2bdf0997c29eca821604ac09f43b9c4e29bd8d33f3a68357bb4e730cfへ復元、外部tracked clean。未測定のOS実機/PSS/CPU/latencyをこのGOで代替しない。

## 子の未結合穴を閉じた根拠

- 01→02: pure AppCall/selector/UUID/宣言/予算をcurrent domainのmain/view/明示projectと接続。02の普通保存/Source scope metadata、actual SDKが読むext.panes、actual2 matrixの同じbinding/UUID/配置の通常restartで確認。
- 02→03: Hubが唯一のdomain更新元、Registry→Source Doc→Modelの現在guard/actual revision、terminalだけのspawn/回収、owned AppJob/AppReportとactual保存effect/publicationを03 runtime52と既存server/PTY/拡張全入口で確認。通常構造操作のguardをapp閉鎖APIで迂回しない。
- 03→04: actual private CallerGrant/ConnectionGrantとauthor RunContext、typed final send、登録版/instance/anchor/keyをimmutable capture。Runtime52の早い/遅い作者、Full/sent/未送信/期限/失効/Caller drop/cleanupと、Rust/Node SDK strict値/stdio/実CLIで確認。literal peerは認可の証明ではなくtransport契約として区別。親D4でactual producer順とCLI分類の不整合を修正前FAILEDへ落とし、正式差し戻し/negative/exact復元/52CLI/fresh R3で解消。
- 03/04→05: real Rust/Node SDK/native Authority/session/実画面grant/API/実CLI/配信Vue2 matrixをprivate state/portで起動。project要件、static/可視action/semantic、UI echo/u64、CLI list/call/known、pane/tab target、7配置への同じinstance移動、通常restart/UUID、実停止/再開・closureがpass。
- shared display→05: actual DisplayClient/FrameHost/DisplayFocus/操作ownerを共有。main/mobile/UUID追加名の一mount・unselected body無し・通常面重複無し・実anchorを隠したzoom・terminal DOM保持をactual Node/native経路と117browserで確認。既存3OSを未検証のまま合格扱いせず、現Linux/Chromium範囲に限定する。
- UI interaction: named dialog、cancel初期focus、現在revision/run/digest/epochで再確認、一送信/known ID/最大32/累計30read、authreset、unselected/hidden/dispose owner、実PTY入力/IME/clipboard/同時pane/resize/zoom/狭幅/基本display、late callbackを単独契約＋実DOMで確認。async拒否理由はfresh R1修正後のDOMとnegative、空workspace後の結果入口は実状態で確認。
- 追加AC-I4: 実state_changed遅延後の利用者focusをactual Node SDK/native/API/配信画面で確認。05修正と実build single-protection negative/exact source+全asset+native binary復元、117browser/actual2再GO、fresh R3=0。元caseの入力拡張で件数を水増ししない。
- 既存SDK配布: packaged user/projectの実Rust/Node enable/承認/restart/更新/失効2caseをcurrent module一つのfixture更新で再GO。製品fallback/旧状態readerは追加せず、親失敗rawと04修正R4/外部起動を記録。

## 受け入れ基準ごとの判定

- AC1: pass — actual current catalog/project条件/両target/宣言配置、実承認/無効/Scope/current grant/Source revision、変更時の型付き拒否と固定理由。03 runtime52、実配布/管理、117browser、actual2 matrix。
- AC2: pass — actual create/add/move/remove/closeと通常保存/restartで同じUUID/参照、main無PTY、real Hub/Sourceへのpublication/失効/遅いIOのeffect。domain/Hub/runtimeの子結果と実matrixを結合して確認。
- AC3: pass — actual served main/追加viewと停止/未提供、現在の型と表示permission契約、global script設定/現在author allowを含む基本display実SDK試験。一致しない/不明な未提供理由は推測せず、未提供を別PTY/別ownerで隠さない。117browser/実FrameHostで検証。
- AC4: pass — actual Rust/Nodeのapp.register/call/result、共有処理とUI/CLI/u64、wrong target/unpublished name/old run/version/偽resultをruntime/host/SDK/実経路で拒否。Raw schema/result_jsonをeval/丸めしない。
- AC5: pass — runtime52のactual accepted所有/Caller drop/期限/停止/target change/late result/保存cleanupと、SDK/CLI/GUIのknown ID/no replayを照合。queue/実enqueue/作者完了を分け、post-attempt4xxもunknownへ修正。actual recordだけをそのeffectとして表示。
- AC6: pass — strict current budgets/個数/byte/depth/node/rate/journal/保持・実slow peer/EOF/FD/回収、診断非漏洩。任意scriptのOS heap/CPU上限や未測定資源改善を保証しない。
- AC7: test範囲pass — 全子review/parent cross R1=0、各negative/exact復元、committed外部の恒久23入口と変更面再検証はGO。親fresh final reviewとlocal deliverの完了後に最終チェックする。
- AC-I1: pass — actual named app/view入口、両target、明示確認/取消、追加/閉鎖を実state/DOMで確認。
- AC-I2: pass — immutable expected current revision/run/digest/epoch、対象変更/切断/timeoutからmutationを自動再送せずknown結果だけ読む。actual producer/consumer順を検証。
- AC-I3: pass — Tab/Shift+Tab/Enter/Space/Escapeで入口/選択/確認/結果/戻り、無効/停止/拒否理由とraw bounded paramsのテキスト入力。
- AC-I4: pass — 初期heading/cancel/live opener、実script focus所有/late read、最後のworkspace後の結果入口、遅い閉鎖state通知後の新しいfocusを保持。
- AC-I5: pass — real terminal/IME/clipboard/同時pane/ratio/zoom/resize/基本displayとmodal/frame境界を維持。Frame/端末購読を分離し未選択app用PTYを作らない。

## 未検証の穴

本家族範囲の未解決test失敗0。pure/internal/literal fixtureをactual permission/全GUI結合の代替にせず、上記2種類の証拠を区別した。残artifact HTTP、task/desktop routing、上位T8〜T13の業務/CLI/TUI/native desktop/media/Python/他OS/正式性能/配布は未完了であり、この家族の119/23入口から全移行完了と主張しない。Nodeは通常JS拡張とVue開発だけ、完全新規ユーザー向けcurrent形式であり初回引継ぎ/旧互換readerは本体へ追加しない。

親fresh final R1もCHECK: ok/FINDINGS: 0で通過。AC7の最終独立reviewを完了し、local deliver記録と上位進捗同期へ進む。
