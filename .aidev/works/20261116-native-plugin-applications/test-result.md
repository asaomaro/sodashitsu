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
