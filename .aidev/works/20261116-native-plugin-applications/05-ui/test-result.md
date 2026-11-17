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
