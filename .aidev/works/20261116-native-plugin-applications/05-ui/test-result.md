# テスト結果: current Vue apps / views / operations

## 実行したもの
- `pnpm --dir web test`: 308 passed / 0 failed / 0 skipped（t6-all-unit.log）。T1のcurrent JSON/Client、T2 one catalog read、T3 accepted owner、T4投影と既存全unit。scopedやnegative後の再実行を加算しない。
- `pnpm --dir web exec playwright test`: 116unique。初回113pass/3failをraw保持（t6-all-browser.log）。接続statusの範囲修正と新inactive表示へのassert更新、現在Rust fixture再build後に当該3件＋関連actual App1件を再検証し4pass（t6-repair-browser.log）。negative後の関連4件もpass（t6-final-selected-browser.log）。既存IME/clipboard/history/keyboard/複数pane/zoom/表示/拡張/登録を含む。再実行を加算しない。
- `pnpm --dir web exec playwright test --config apps-integration.config.ts`: Rust/Node各1の2unique pass。実current Entry/Authority/session/grant/SDK/API/CLI/served Vue。requires_project、main無PTY、可視/semantic共通counter、u64のUI echoとCLI list/call/known、pane/tab targetと同じinstanceの7配置、通常保存/再起動/UUID、実run停止/再開、guarded close。t7-integration-verified.log。
- 合計308+116+2=426unique passed、未解決failed0、runner skipped0。typecheck/buildとsmokeスクリプト構文確認pass。Rust側の以前のunit件数は子の成功数へ加算しない。
- 33valid selected single-policy negatives（T1=7/T2=5/T3=7/T4=4/T5=5/T6=5）。各raw指定FAIL/expect/AssertionErrorと元bytes/SHA復元を保持。T6の3ケースはVueとnative embedded binaryの実再build、2ケースは実SFC再build。全dist/native binaryもexact復元。中断した最初のnegative driverは0件として別raw/restoration保持し加算しない。
- T1〜T6独立taskcheck6件（T5/T6各should1修正R2=0）、cross R1=0。T7は試験/文書のみで計画どおりcross対象、T8はtest/review確認で自前product差分無し。

## 受け入れ基準ごとの判定
- AC1: 子Vue範囲pass — current coherent catalog/候補/実run/digest/revision、project要件と両target/宣言配置、古い確認の破棄。値参照を認可と呼ばない。
- AC2: 子Vue範囲pass — persistent bindingだけを描画参照としEntry/本文shadowなし。actual matrixでproject/instance/pane/view UUIDとplacementを通常restart後に確認。Hub/Registry/Sourceの内部race/保存失敗は03/親。
- AC3: 子Vue範囲pass — main/mobile/UUID viewの実owner＋anchor＋完全名、一mount、通常面との重複排除、inactive/未提供/既知不許可/失敗理由。7固定配置・狭幅・初期幅観測・無PTYと実SDK表示。
- AC4: 子Vue範囲pass — raw params/schema/result_json/u64、作者可視actionとsemantic/UI/CLIが共通処理を実行。新callbackを偽grant/readyへ置換しない。全失効/作者result攻撃matrixは親。
- AC5: 子Vue範囲pass — 一intent/knownUUID/no replay、post-transport失敗はunknown、累計30×2秒read-only、32記録/全inflight、authreset/dispose実所有。dialog閉鎖/再接続/late callbackの契約と実閉鎖後known read。親D4のCLI4xx効果分類は本子の完了で解消したとしない。
- AC6: 子Vue範囲pass — finite current JSONのbyte/depth/node/duplicate/UUID/型、1actual catalog read/2秒、32owner/30reads、schema eval無し、rawopaque整数保持。OS heap/CPU保証や正式PSS比較ではない。
- AC7: 子範囲pass — 重要taskcheck/cross、33negative/復元、単独正式検証とcommitted外部smoke/fresh final（結果は後述）。全23恒久smokeと家族全12ACの統合は親。
- AC-I1: pass — named selector/対象/追加/閉鎖/取消と実保存操作をDOMで確認。
- AC-I2: pass — 実epoch/Source/run/digest現在確認、explicit cancel初期focus、一送信とknown結果。
- AC-I3: pass — Tab/Shift+Tab/Enter/Space/Escape、raw JSON入力、modal key/paste/wheel境界。
- AC-I4: pass — live heading/opener、script trusted engage/Escape/cooldown、late一覧read・世代/focus、空workspace後の結果入口。
- AC-I5: pass — 既存real PTY/IME/clipboard/複数pane/ratio/zoomを保持。実tab view anchorを隠してzoomしても表示、terminal DOM同一、narrow mainの未選択bodyを取得しない。

## 失敗の証跡
正式testではcoding内の現在pass結果を再利用し、committed外部起動を確認する。coding内で観測した初回失敗/修正前negativeは各raw logを保持し、未解決へ残していない。T1初回型/fixture、T5のcatalog反応性/暗黙select label、T6のstatus selector/古いfixture、T7のquota/session/titleの試験入力修正をdecisions D2/D6/D9/D11へ記録。

全browser初回の実出力（抜粋、全文[t6-all-browser.log](t6-all-browser.log)）：

```
  1) tests/browser.spec.ts:450:1 › restored app content has no terminal renderer or terminal subscriptions 

    Error: expect(locator).toHaveText(expected) failed

    Locator: getByRole('status')
    Expected: "接続済み"
    Error: strict mode violation: getByRole('status') resolved to 2 elements:
        1) <span role="status" class="connection" data-phase="ready">接続済み</span> aka getByText('接続済み')
        2) <p role="status">拡張が停止中、または現在の対象外です。</p> aka getByText('拡張が停止中、または現在の対象外です。')

    Call log:
      - Expect "toHaveText" getByRole('status') with timeout 8000ms
      - waiting for getByRole('status')
        2 × locator resolved to <span role="status" class="connection" data-phase="connecting">接続中</span>
          - unexpected value "接続中"


       at harness.ts:24

      22 |  try{await soda.start();await use(soda);}finally{await soda.stop();await rm(directory,{recursive:true,force:true});}
      23 | }});
    > 24 | export async function login(page:Page,soda:Harness){await page.goto(soda.url);await page.getByLabel('ログイントークン').fill(soda.token);await page.getByRole('button',{name:'ログイン',exact:true}).click();await expect(page.getByRole('status')).toHaveText('接続済み');}
         |                                                                                                                                                                                                                                         ^
      25 | export async function create(page:Page,soda:Harness,shell='/bin/sh'){
      26 |  await page.getByRole('button',{name:'ワークスペースを作成',exact:true}).click();await expect(page.getByRole('dialog')).toBeVisible();
      27 |  await page.getByLabel('作業フォルダ（絶対パス）').fill(soda.project);await page.getByLabel('起動するプログラム').fill(shell);await page.getByRole('button',{name:'作成して起動'}).click();
        at login (/workspaces/sodashiitsu-rust/web/tests/harness.ts:24:233)
        at /workspaces/sodashiitsu-rust/web/tests/browser.spec.ts:462:2

```

T7初回はmain＋複数viewがpaneあたりpanel4上限を超える入力だったため、現在の予算を守る2viewを動かすfixtureへ修正（t7-integration-initial.log）。次の試験では通常再起動がsessionを保つことを無視したlogin入力待ちを修正（t7-integration.log、Rust1fail/Node1interrupted）。停止時に宣言titleがなくなることを尊重してUUIDから理由表示を観測へ修正（t7-integration-final.log）。本体に移行/互換回避を追加せず、現在の契約に試験を揃えた。修正後の実出力：

```

Running 2 tests using 1 worker

(node:415039) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/2] tests/apps-integration.spec.ts:29:44 › actual Rust app connects project, all placements, semantic UI and CLI, restart and run invalidation
[2/2] tests/apps-integration.spec.ts:29:44 › actual Node app connects project, all placements, semantic UI and CLI, restart and run invalidation
  2 passed (1.1m)
```

T5 pending read失効とT6空workspace結果入口の修正は、独立R1→report→修正→単一保護negative→exact復元→positive→R2ゼロを記録。33negativeの全文とrestoration JSONは同work内。native buildを省略したfalse green、構文失敗、中断をnegative成功にしない。

## 起動確認（smoke）
committed独立worktreeと別Cargo targetの新しい`smoke --apps`を正式testで確認する。恒久23設定を一時scoped入口へ切り替え、finallyで元bytes/SHAへ戻す。生出力とmetadataは完了後に追記する。

## 未検証の穴
- 親: 家族全体のAPI/Authority/Hub/Registry/journal/保存IO/失効/caller drop/遅い作者/cleanupの横断matrix、親D4の04 CLI受付後4xx分類修正、全23恒久smokeと全12ACの最終統合受入。今回のreal SDK/Vue経路2ケースだけで置換しない。
- 上位: artifact/task/desktop routing、残workspace/Git/agents/ask/schedules/machines/remote等、全CLI/TUI/native desktop/media/Python、OS別実機と正式PSS/CPU/latency、配布/更新。未測定を合格済みとしない。
- 純粋Vue/FrameHost/DisplayClient契約fixtureはfake transportと明記し、実認可の根拠と区別する。2つのreal matrixとnativeバイナリ実配信を別に観測する。

## committed外部起動確認の結果
独立worktree @c8701b7、別Cargo targetの実release起動で新しい`--apps`入口がGO。app値36/実runtime52、実SDK stdio2、literal CLI TLS1とactual Rust/Node matrix2を通す（上流/再実行の固有件数を本子へ水増ししない）。外部tracked clean、恒久23configはfinallyでexact bytes/SHA739fb1a2bdf0997c29eca821604ac09f43b9c4e29bd8d33f3a68357bb4e730cfへ復元。external-smoke-env.json参照。

```
smoke: 20261116-native-plugin-applications/05-ui
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-plugin-applications に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --apps

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 10 tests
..........
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 8 tests
........
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 12 tests
............
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s


running 6 tests
......
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s


running 52 tests
....................................................
test result: ok. 52 passed; 0 failed; 0 ignored; 0 measured; 124 filtered out; finished in 26.87s

app SDK stdio contract: actual example process; register key/version; main and UUID panel/band; shared visible/semantic increment; exact u64 echo/result; invalid input; stale action; current panes removal and clean EOF: pass
app SDK stdio contract: actual example process; register key/version; main and UUID panel/band; shared visible/semantic increment; exact u64 echo/result; invalid input; stale action; current panes removal and clean EOF: pass
semantic CLI TLS contract: verified owned CA and hostname, unknown/wrong CA and hostname rejected, unsafe/oversized/invalid CA rejected before send, fixed ID/outcome retained, only one request: pass

Running 2 tests using 1 worker

(node:445500) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/2] tests/apps-integration.spec.ts:29:44 › actual Rust app connects project, all placements, semantic UI and CLI, restart and run invalidation
[2/2] tests/apps-integration.spec.ts:29:44 › actual Node app connects project, all placements, semantic UI and CLI, restart and run invalidation
  2 passed (1.1m)
smoke: pass (exit 0)
```

## 正式review R1差し戻し後の検証
fresh reviewで非同期record.error理由の未表示を検出し、review理由→sent_back→test/coding取消→coding startの順で修正。新DOM回帰は修正前に次の実expect失敗を確認（全文review-before-fix.log）。

```

Running 1 test using 1 worker

(node:458252) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/1] tests/apps-ui.spec.ts:94:1 › asynchronous config rejection exposes the fixed current target reason with its actual effect
  1) tests/apps-ui.spec.ts:94:1 › asynchronous config rejection exposes the fixed current target reason with its actual effect 

    Error: expect(locator).toContainText(expected) failed

    Locator: getByRole('dialog', { name: 'アプリ/ビュー', exact: true }).getByRole('region', { name: 'アプリ操作の結果', exact: true })
    Expected substring: "現在の対象または宣言が変わりました。候補を更新して選び直してください。"
    Received string:    "create · 拒否操作ID: 1236e2a0-6341-45b4-81eb-ebcfa1861497処理の反映: 反映なし自動照会 0 / 30回結果を確認"
    Timeout: 8000ms

    Call log:
      - Expect "toContainText" getByRole('dialog', { name: 'アプリ/ビュー', exact: true }).getByRole('region', { name: 'アプリ操作の結果', exact: true }) with timeout 8000ms
      - waiting for getByRole('dialog', { name: 'アプリ/ビュー', exact: true }).getByRole('region', { name: 'アプリ操作の結果', exact: true })
        20 × locator resolved to <section data-v-5ba9aafd="" aria-label="アプリ操作の結果" class="display-operation">…</section>
           - unexpected value "create · 拒否操作ID: 1236e2a0-6341-45b4-81eb-ebcfa1861497処理の反映: 反映なし自動照会 0 / 30回結果を確認"


      93 | });
      94 | test('asynchronous config rejection exposes the fixed current target reason with its actual effect',async({page,soda})=>{
    > 95 |  await prepare(page,soda);await call(page,'rejectConfig');const dialog=await openManager(page);await dialog.getByRole('button',{name:'アプリを開く: アプリ例',exact:true}).click();await dialog.getByRole('button',{name:'確認した操作を実行',exact:true}).click();const result=dialog.getByRole('region',{name:'アプリ操作の結果',exact:true});await expect(result.getByRole('status')).toHaveText('create · 拒否');await expect(result).toContainText('処理の反映: 反映なし');await expect(result).toContainText('現在の対象または宣言が変わりました。候補を更新して選び直してください。');expect(await tape(page,'submitted')).toHaveLength(1);
         |                                                                                                                                                                                                                                                                                                                                                                                                                                                                ^
      96 | });
      97 |
        at /workspaces/sodashiitsu-rust/web/tests/apps-ui.spec.ts:95:448

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/apps-ui-asynchronous-confi-d38aa-ason-with-its-actual-effect/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/apps-ui-asynchronous-confi-d38aa-ason-with-its-actual-effect/error-context.md


  1 failed
    tests/apps-ui.spec.ts:94:1 › asynchronous config rejection exposes the fixed current target reason with its actual effect 
```

理由表示だけを外すsingle-policy negativeも実SFC buildで同じexpect失敗、exact SHA復元（review-negative-*.log/JSON）。修正後の件数はunit308＋browser119=427unique、negative34。以前の426/33を重複加算せず更新する。変更のないunit/SDK/CLIは前回passを再利用し、修正されたVue結果表示と追加回帰を再検証する。

修正後の関連browser15/build/typecheck pass（review-repair-browser.log）、unresolved0。committed修正 @33d7721を別Cargo target/実releaseで起動し、変更面の理由表示DOMと実SDK/native App起動の2ケースを再smokeしてGO。既存のcore/SDK/CLI matrixはproduct不変更で前回GOを再利用する。恒久23設定と外部tracked cleanをexact確認（external-repair-env.json）。

```
smoke: 20261116-native-plugin-applications/05-ui
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-plugin-applications に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && pnpm --dir web exec playwright test apps-ui.spec.ts --grep 'asynchronous config rejection|served App opens'

Running 2 tests using 1 worker

(node:473028) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/2] tests/apps-ui.spec.ts:75:1 › served App opens a real Node app without a PTY and routes closure through the guarded config owner
[2/2] tests/apps-ui.spec.ts:94:1 › asynchronous config rejection exposes the fixed current target reason with its actual effect
  2 passed (13.7s)
smoke: pass (exit 0)
```

## 親AC-I4から: 遅い実state通知と現在focus
実Node SDK/native/grant/API/配信Vueの既存caseへstate_changed遅延の入力を追加。app閉鎖の受付後に利用者が旧tab controlへfocusを移し、元の実frameを配信してterminal描画完了後もfocusを保つことを確認する。修正前実出力：

```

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

旧app/view tabの選択補修が新focusを奪わない条件を追加。保護1個だけ除去したVue/native実buildでも同expect失敗、source/全dist/native binary exact復元（parent-focus-negative-*.log/JSON）。actual対象caseは修正後pass（parent-focus-positive.log）。元の427uniqueの入力拡張として再加算せず、negative35へ更新。Rootの通常terminal初期focus/購読は変更せず、関連実DOMと外部恒久web/apps入口を再検証する。

parent focus修正committed @3300326の外部別target/実embedded assetsで恒久web117とactual Rust/Node matrix2がGO。変更のないunit308を再加算せず固有427、negative35。その他21恒久入口は製品不変更で以前のGOを再利用し、設定23はexact bytes/SHA739fb1a2bdf0997c29eca821604ac09f43b9c4e29bd8d33f3a68357bb4e730cfへ復元・外部tracked clean（parent-focus-external-env.json）。

```
smoke: 20261116-native-plugin-applications/05-ui
note: 起動確認は work 全体の性質なので、記録は親 20261116-native-plugin-applications に刻みます
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --web

Running 117 tests using 1 worker

(node:639476) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/117] tests/apps-ui.spec.ts:18:1 › selected main and UUID view mount once; unselected mobile never reads or becomes ready
[2/117] tests/apps-ui.spec.ts:24:1 › disclosure releases the frame and explicit opening reads it again; inactive closes all resources
[3/117] tests/apps-ui.spec.ts:29:1 › all fixed placements keep headings and the center reachable at desktop and narrow widths
[4/117] tests/apps-ui.spec.ts:36:1 › script engagement uses the shared trusted focus owner and Escape restores its live heading
[5/117] tests/apps-ui.spec.ts:43:1 › named native dialog cancels without a mutation and returns focus to its live opener
[6/117] tests/apps-ui.spec.ts:46:1 › main, view target placement and project changes require explicit single confirmation
[7/117] tests/apps-ui.spec.ts:52:1 › actual connection generation rejects a confirmation and focuses the live heading
[8/117] tests/apps-ui.spec.ts:55:1 › public operation schemas stay text and exact integer JSON survives explicit confirmation
[9/117] tests/apps-ui.spec.ts:58:1 › late public list after closing does not steal focus or survive reopening, and modal keys stay inside
[10/117] tests/apps-ui.spec.ts:62:1 › current source change discards an unsubmitted confirmation and invalid JSON never reaches the owner
[11/117] tests/apps-ui.spec.ts:66:1 › narrow named dialog keeps confirmation and cancellation controls reachable
[12/117] tests/apps-ui.spec.ts:69:1 › pending public list is cancelled on a current epoch change and gives a new selection instruction
[13/117] tests/apps-ui.spec.ts:75:1 › served App opens a real Node app without a PTY and routes closure through the guarded config owner
[14/117] tests/apps-ui.spec.ts:94:1 › composed narrow app selects the mobile face before any body read and never mounts duplicate generic surfaces
[15/117] tests/apps-ui.spec.ts:97:1 › asynchronous config rejection exposes the fixed current target reason with its actual effect
[16/117] tests/browser.spec.ts:9:1 › login, cancel, shell, native Unicode/IME/clipboard, focus and narrow geometry
[17/117] tests/browser.spec.ts:35:1 › stop/cancel/new run/delete and normal restart keep UUIDs without adopting a process
[18/117] tests/browser.spec.ts:47:1 › network reconnect gets a new connection and never replays an old input batch
[19/117] tests/browser.spec.ts:56:1 › malformed current frames stop input until explicit reconnect; logout revokes the other tab
[20/117] tests/browser.spec.ts:65:1 › failed start and oversized paste are visible failures without an implicit fallback
[21/117] tests/browser.spec.ts:72:1 › actual VT history, attributes, alternate screen and enhanced input reach the same raw process
[22/117] tests/browser.spec.ts:111:1 › repeated subscription failures stop automatic reconnect after six attempts
[23/117] tests/browser.spec.ts:118:1 › keyboard alone reaches dialogs, pane selection, history and copy after process exit
[24/117] tests/browser.spec.ts:128:1 › a pending first commit keeps select-all disabled and never focuses an unpainted terminal
[25/117] tests/browser.spec.ts:137:1 › malformed native wide-cell layout closes without rendering or ACK
[26/117] tests/browser.spec.ts:146:1 › workspace tabs add, split, name, reorder and close real panes
[27/117] tests/browser.spec.ts:168:1 › a delayed created pane deleted by another client never leaves the browser on a missing selection
[28/117] tests/browser.spec.ts:181:1 › a delayed add result preserves a manually focused inactive tab after closing the pending dialog
[29/117] tests/browser.spec.ts:192:1 › keyboard alone manages tabs and panes in a narrow viewport without leaking UI keys
[30/117] tests/browser.spec.ts:206:1 › stale dialog targets and malformed topology replies stay visible without retargeting a pane
[31/117] tests/browser.spec.ts:219:1 › a failed late reply keeps a different tab focus and never resends an accepted add
[32/117] tests/browser.spec.ts:228:1 › closing a tab rechecks a changed confirmation set before sending any close
[33/117] tests/browser.spec.ts:239:1 › the server rejects an unseen changed close set before any pane exits and the UI asks again
[34/117] tests/browser.spec.ts:253:1 › a delayed native close event cannot clear a newly reopened confirmation
[35/117] tests/browser.spec.ts:261:1 › nested panes retain their own output, splitter preview cancels, and zoom restores running panes
[36/117] tests/browser.spec.ts:303:1 › real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions
[37/117] tests/browser.spec.ts:352:1 › a delayed pane status and first paint preserve a newer keyboard focus on an inactive tab
[38/117] tests/browser.spec.ts:365:1 › a hidden status HTTP read aborts before it can block another panes in-flight unsubscribe
[39/117] tests/browser.spec.ts:387:1 › pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection
[40/117] tests/browser.spec.ts:411:1 › a delayed zoom reply keeps a later keyboard focus on an inactive tab
[41/117] tests/browser.spec.ts:423:1 › closing the selected pane retains the surviving terminal widget and its input ownership
[42/117] tests/browser.spec.ts:435:1 › an accepted resize reports its original pane and run after switching tabs
[43/117] tests/browser.spec.ts:450:1 › restored app content has no terminal renderer or terminal subscriptions
[44/117] tests/display-browser.spec.ts:25:44 › actual Rust SDK drives current static/script Vue, exact integers, reconnect, policy and closure
[45/117] tests/display-browser.spec.ts:25:44 › actual Node SDK drives current static/script Vue, exact integers, reconnect, policy and closure
[46/117] tests/display-browser.spec.ts:48:1 › global script policy never substitutes for the actual extension allow
[47/117] tests/display-frame.spec.ts:52:1 › fixed public pages have distinct CSP/sandbox/permissions and no external script bridge entry
[48/117] tests/display-frame.spec.ts:71:1 › actual static opaque frame binds blank once, renders sanitized Markdown, and submits trusted string fields
[49/117] tests/display-frame.spec.ts:86:1 › parent rejects real opaque wrong-window/wrong-nonce/wrong-protocol bootstrap before accepting one current port
[50/117] tests/display-frame.spec.ts:110:1 › actual script frame preserves 64bit data, blocks parent/auth networking/eval, and ignores public-window action forgeries
[51/117] tests/display-frame.spec.ts:126:1 › static form is reachable from the parent head with Tab and submits with Enter
[52/117] tests/display-frame.spec.ts:139:1 › actual trusted Escape is captured before author code and returns focus to the live parent head
[53/117] tests/display-frame.spec.ts:147:1 › second iframe load closes the current realm and rejects old renderer/data observations
[54/117] tests/display-frame.spec.ts:156:1 › queued old port actions are discarded on close and cannot affect a replacement frame
[55/117] tests/display-frame.spec.ts:165:1 › static excessive DOM reports only fixed render_failed and removes the frame
[56/117] tests/display-frame.spec.ts:171:1 › visible frame ping has one pending ID, exact pong progress, and cleanup on close
[57/117] tests/display-frame.spec.ts:181:1 › visible unanswered ping closes after the real deadline while hidden host keeps no pending ping
[58/117] tests/display-ui.spec.ts:23:1 › static panel and band preserve the terminal widget and focus through metadata and body changes
[59/117] tests/display-ui.spec.ts:37:1 › native disclosure closes the frame and reopening reads the current body without optimistic dismiss
[60/117] tests/display-ui.spec.ts:51:1 › static form Tab and Enter produce one current action and blocked frames accept no interaction
[61/117] tests/display-ui.spec.ts:61:1 › local body errors offer a read-only retry and narrow panes keep terminal and heads reachable
[62/117] tests/display-ui.spec.ts:72:1 › minimum-height pane keeps the terminal inside its actual available content height
[63/117] tests/display-ui.spec.ts:78:1 › narrow terminal without display panels uses the full available pane height
[64/117] tests/display-ui.spec.ts:84:1 › script interaction starts only after a trusted parent gesture and Escape restores the live head
[65/117] tests/display-ui.spec.ts:94:1 › actual unauthorized DOM focus is restored and three attempts close the pane script until cooldown
[66/117] tests/display-ui.spec.ts:109:1 › leaving or blocking script engagement and controlled visibility invalidation never restore stale focus
[67/117] tests/display-ui.spec.ts:124:1 › offscreen script frames cannot engage and scrolling away ends the current engagement
[68/117] tests/display-ui.spec.ts:131:1 › a child window focus attempt returns to the live static frame that previously held keyboard focus
[69/117] tests/display-ui.spec.ts:147:1 › display settings require confirmation, support keyboard cancellation, and return to the live opener
[70/117] tests/display-ui.spec.ts:154:1 › accepted settings keep the same operation ID when closed before the response and are never resent on reopening
[71/117] tests/display-ui.spec.ts:160:1 › a lost settings response is observed by its known ID without resending the mutation
[72/117] tests/display-ui.spec.ts:165:1 › actual saved preference and incomplete cleanup remain visible together for an uncertain settings result
[73/117] tests/display-ui.spec.ts:170:1 › late settings reads cannot overwrite a newer dialog lifetime
[74/117] tests/display-ui.spec.ts:175:1 › a connection change invalidates unsubmitted settings confirmation and requires a fresh current read
[75/117] tests/display-ui.spec.ts:181:1 › settings trap real keyboard focus and stop controlled paste and wheel events at the dialog boundary
[76/117] tests/display-ui.spec.ts:188:1 › completed display actions remain observable after their face disappears without claiming handler completion
[77/117] tests/display-ui.spec.ts:193:1 › settings automatic observation stops at thirty total reads across closing and reopening then permits only manual reads
[78/117] tests/display-ui.spec.ts:200:1 › disabling script settings confirms closure and submits the explicitly chosen false value
[79/117] tests/display-ui.spec.ts:204:1 › a changed actual generation rejects an old settings confirmation before accepting an intent
[80/117] tests/display-ui.spec.ts:208:45 › settings rejected effects do not label recorded preferences as saved
[81/117] tests/display-ui.spec.ts:208:45 › settings unknown effects do not label recorded preferences as saved
[82/117] tests/display-ui.spec.ts:215:1 › served header actions remain reachable at intermediate widths after adding display settings
[83/117] tests/display-ui.spec.ts:226:1 › an actual generation change before confirmation returns focus to the live dialog heading
[84/117] tests/display-ui.spec.ts:230:1 › policy result waiter observes the new operation among identical older saved preferences
[85/117] tests/display-ui.spec.ts:237:1 › author updates retain local disclosure and fetch the latest body only when explicitly opened
[86/117] tests/display-ui.spec.ts:244:1 › app content unmounts the terminal even while old terminal status is still present
[87/117] tests/extensions-browser.spec.ts:15:1 › actual Rust and Node peers expose full current registration, logs and explicit saved controls
[88/117] tests/extensions-browser.spec.ts:31:1 › project decisions confirm the actual root and complete JSON, and enabling does not approve it
[89/117] tests/extensions-browser.spec.ts:43:1 › modal traps keyboard, stops observations on close and stays within a 390px viewport
[90/117] tests/extensions-browser.spec.ts:59:1 › an accepted change survives close and reopen without replay or a late focus steal
[91/117] tests/extensions-browser.spec.ts:69:1 › closing an unsubmitted confirmation discards it while retaining no change request
[92/117] tests/extensions-browser.spec.ts:77:1 › returning from details restores the same registration button
[93/117] tests/extensions-browser.spec.ts:82:1 › periodic observation does not repeatedly fetch full registration JSON
[94/117] tests/extensions-browser.spec.ts:89:1 › a changed digest invalidates confirmation and removal falls back to the manager heading
[95/117] tests/extensions-browser.spec.ts:100:1 › a renewed real connection reads a known accepted result after a lost HTTP reply without replay
[96/117] tests/extensions-browser.spec.ts:115:1 › closing a pending registration read aborts it and ignores the late reply after reopen
[97/117] tests/extensions-browser.spec.ts:124:1 › session revocation clears private candidates and operation results from the UI
[98/117] tests/extensions-browser.spec.ts:133:1 › dismissing a completed result retains a keyboard focus inside the modal
[99/117] tests/extensions-browser.spec.ts:139:1 › keyboard alone selects, reads logs, cancels, confirms and returns without leaking PTY input
[100/117] tests/registrations-browser.spec.ts:18:1 › current managed metadata survives actual screen read confirmation and save
[101/117] tests/registrations-browser.spec.ts:31:1 › actual Rust and Node registrations save through the UI, preserve complete fields and order, remove and restart
[102/117] tests/registrations-browser.spec.ts:49:1 › project registration shows the resolved destination and still needs separate approval
[103/117] tests/registrations-browser.spec.ts:61:1 › manual source changes conflict without overwrite or replay and retain the submitted input for copying
[104/117] tests/registrations-browser.spec.ts:70:1 › duplicate keys reach native validation unchanged and a malformed source is never repaired by the UI
[105/117] tests/registrations-browser.spec.ts:78:1 › an accepted edit survives close, reopen and lost reply with only known-ID reads and no late focus steal
[106/117] tests/registrations-browser.spec.ts:85:1 › keyboard cancellation, narrow layout and text input stay inside the editor without PTY keys
[107/117] tests/registrations-browser.spec.ts:95:1 › connection renewal keeps a copyable draft but invalidates its old source and never rebinds a new version
[108/117] tests/registrations-browser.spec.ts:106:1 › a closed pending source read is aborted and cannot overwrite a later draft or steal focus
[109/117] tests/registrations-browser.spec.ts:114:1 › automatic result reads stop cumulatively at thirty across reopening and manual reads never restart them
[110/117] tests/registrations-browser.spec.ts:127:1 › session revocation removes private draft and retained registration outcomes before a new login
[111/117] tests/registrations-browser.spec.ts:134:1 › acknowledging a result or discarding a draft leaves keyboard focus inside the editor
[112/117] tests/registrations-browser.spec.ts:140:1 › a manual result read keeps focus inside while its button is disabled and the reply is delayed
[113/117] tests/registrations-browser.spec.ts:147:1 › connection loss during confirmation returns to a disabled copyable draft with focus still inside
[114/117] tests/registrations-browser.spec.ts:155:1 › changing the destination discards an unsubmitted confirmation and read never creates the missing project folder
[115/117] tests/registrations-browser.spec.ts:162:1 › saving identical current content reports no change and preserves original file bytes and permissions
[116/117] tests/registrations-browser.spec.ts:167:1 › a full 64KiB current document crosses the read envelope intact and every entry remains editable
[117/117] tests/registrations-browser.spec.ts:173:1 › one full document-sized entry remains editable when pretty printing would exceed the raw input limit
  117 passed (6.4m)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && pnpm --dir web exec playwright test --config apps-integration.config.ts

Running 2 tests using 1 worker

(node:651826) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/2] tests/apps-integration.spec.ts:29:44 › actual Rust app connects project, all placements, semantic UI and CLI, restart and run invalidation
[2/2] tests/apps-integration.spec.ts:29:44 › actual Node app connects project, all placements, semantic UI and CLI, restart and run invalidation
  2 passed (1.1m)
smoke: pass (exit 0, 2 本)
```
