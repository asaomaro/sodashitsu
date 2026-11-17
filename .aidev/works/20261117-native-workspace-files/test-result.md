# 親統合テスト: current PJファイルfamily

## 初回の検証と失敗の証跡
全3子review後、新しいparent integration2caseを実server/privateFS/currentAPI/servedVueへ追加した。別workspaceのnative publication中にもcurrentPJ ticket/editor focus/terminal identityと実clipboard編集が維持されるcaseはpass。通常native再起動のcaseはHTTP error envelopeのtest期待値をflat文字列と誤記し、実current契約のnested error.codeに対してfailした。productは正しい404/file_not_foundを返した。

```text

Running 2 tests using 1 worker

(node:3138942) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/2] tests/files-family.spec.ts:8:1 › family unrelated workspace publication keeps the current PJ ticket focus terminal and real clipboard editing
[2/2] tests/files-family.spec.ts:14:1 › family normal native restart retains PJ and file UUID owners while volatile scope and receipts cannot restart a save
  1) tests/files-family.spec.ts:14:1 › family normal native restart retains PJ and file UUID owners while volatile scope and receipts cannot restart a save 

    Error: expect(received).toEqual(expected) // deep equality

    - Expected  - 1
    + Received  + 3

      Object {
    -   "error": "file_not_found",
    +   "error": Object {
    +     "code": "file_not_found",
    +   },
      }

      14 | test('family normal native restart retains PJ and file UUID owners while volatile scope and receipts cannot restart a save',async({page,soda})=>{
      15 |  const requests:{path:string;body:Record<string,string>}[]=[];page.on('request',r=>{if(r.method()==='POST'&&r.url().includes('/api/v1/files/'))requests.push({path:new URL(r.url()).pathname,body:JSON.parse(r.postData()!)});});await configuredFiles(page,soda);await readNotes(page);const before=await state(page,soda),workspace=before.snapshot.workspaces[0]!,pane=workspace.tabs[0]!.panes[0]!.id,d=fileDialog(page),text=d.getByLabel('ファイル本文',{exact:true});await text.fill('survived normal restart');await d.getByRole('button',{name:'保存',exact:true}).click();const result=await settleSave(page,'保存済み'),oldDocument=await result.locator('code').innerText(),oldScope=requests.find(r=>r.path.endsWith('/read'))!.body.scope_id!;await d.getByRole('button',{name:'閉じる',exact:true}).click();await expect(d).not.toBeVisible();await soda.stop();await soda.start({HOME:join(soda.directory,'home'),PATH:'/usr/bin:/bin',LANG:'C.UTF-8',TMPDIR:soda.directory},soda.directory);await page.goto(soda.url);await expect(page.locator('.connection')).toHaveText('接続済み');const restored=await state(page,soda);expect(restored.snapshot.workspaces[0]!.id).toBe(workspace.id);expect(restored.snapshot.workspaces[0]!.project_dir).toBe(soda.project);expect(restored.snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id).toBe(pane);expect((await status(page,soda,pane)).status).toBe('not_running');
    > 16 |  const oldStatus=await page.request.post(soda.url+'/api/v1/files/status',{data:{document_id:oldDocument}});expect(oldStatus.status()).toBe(404);expect(await oldStatus.json()).toEqual({error:'file_not_found'});const staleRead=await page.request.post(soda.url+'/api/v1/files/read',{data:{scope_id:oldScope,path:'notes.txt'}});expect(staleRead.status()).toBe(404);expect(await staleRead.json()).toEqual({error:'file_not_found'});await openFiles(page);await readNotes(page);await expect(text).toHaveValue('survived normal restart');await text.fill('fresh native ticket');await d.getByRole('button',{name:'保存',exact:true}).click();await settleSave(page,'保存済み');const saves=requests.filter(r=>r.path.endsWith('/save'));expect(saves).toHaveLength(2);expect(saves[0]!.body.document_id).not.toBe(saves[1]!.body.document_id);expect(await readFile(join(soda.project,'notes.txt'),'utf8')).toBe('fresh native ticket');
         |                                                                                                                                                                                ^
      17 | });
      18 |
        at /workspaces/sodashiitsu-rust/web/tests/files-family.spec.ts:16:176

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/files-family-family-normal-d12d9-eipts-cannot-restart-a-save/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/files-family-family-normal-d12d9-eipts-cannot-restart-a-save/error-context.md


  1 failed
    tests/files-family.spec.ts:14:1 › family normal native restart retains PJ and file UUID owners while volatile scope and receipts cannot restart a save 
  1 passed (4.5s)

```

親restart caseへ古い文書IDのsave拒否/元file非変更を追加した検証でもHTTP404と実file維持は通った。末尾のbrowser自身request観測にtest側APIRequestContextの前提操作まで含めて3件と数えたため、browser由来の2件と不一致になった。fixture/backend確認とbrowser観測を分け、browserの保存2件だけをexactに数えるようtest期待値を訂正する。product/子承認は不変更。

```text

Running 2 tests using 1 worker

(node:3144349) Warning: The 'NO_COLOR' env is ignored due to the 'FORCE_COLOR' env being set.
(Use `node --trace-warnings ...` to show where the warning was created)


[1/2] tests/files-family.spec.ts:8:1 › family unrelated workspace publication keeps the current PJ ticket focus terminal and real clipboard editing
[2/2] tests/files-family.spec.ts:14:1 › family normal native restart retains PJ and workspace UUIDs while volatile scope and receipts cannot restart a save
  1) tests/files-family.spec.ts:14:1 › family normal native restart retains PJ and workspace UUIDs while volatile scope and receipts cannot restart a save 

    Error: expect(received).toHaveLength(expected)

    Expected length: 3
    Received length: 2
    Received array:  [{"body": {"document_id": "101d69d2-9c16-48d0-83ed-fb6c53703113", "text": "survived normal restart"}, "path": "/api/v1/files/save"}, {"body": {"document_id": "89d9d347-a760-45f6-a7c6-3ad9a3a2ae6c", "text": "fresh native ticket"}, "path": "/api/v1/files/save"}]

      14 | test('family normal native restart retains PJ and workspace UUIDs while volatile scope and receipts cannot restart a save',async({page,soda})=>{
      15 |  const requests:{path:string;body:Record<string,string>}[]=[];page.on('request',r=>{if(r.method()==='POST'&&r.url().includes('/api/v1/files/'))requests.push({path:new URL(r.url()).pathname,body:JSON.parse(r.postData()!)});});await configuredFiles(page,soda);await readNotes(page);const before=await state(page,soda),workspace=before.snapshot.workspaces[0]!,pane=workspace.tabs[0]!.panes[0]!.id,d=fileDialog(page),text=d.getByLabel('ファイル本文',{exact:true});await text.fill('survived normal restart');await d.getByRole('button',{name:'保存',exact:true}).click();const result=await settleSave(page,'保存済み'),oldDocument=await result.locator('code').innerText(),oldScope=requests.find(r=>r.path.endsWith('/read'))!.body.scope_id!;await d.getByRole('button',{name:'閉じる',exact:true}).click();await expect(d).not.toBeVisible();await soda.stop();await soda.start({HOME:join(soda.directory,'home'),PATH:'/usr/bin:/bin',LANG:'C.UTF-8',TMPDIR:soda.directory},soda.directory);await page.goto(soda.url);await expect(page.locator('.connection')).toHaveText('接続済み');const restored=await state(page,soda);expect(restored.snapshot.workspaces[0]!.id).toBe(workspace.id);expect(restored.snapshot.workspaces[0]!.project_dir).toBe(soda.project);expect(restored.snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id).toBe(pane);expect((await status(page,soda,pane)).status).toBe('not_running');
    > 16 |  const oldStatus=await page.request.post(soda.url+'/api/v1/files/status',{data:{document_id:oldDocument}});expect(oldStatus.status()).toBe(404);expect(await oldStatus.json()).toEqual({error:{code:'file_not_found'}});const oldSave=await page.request.post(soda.url+'/api/v1/files/save',{data:{document_id:oldDocument,text:'must not be written'}});expect(oldSave.status()).toBe(404);expect(await oldSave.json()).toEqual({error:{code:'file_not_found'}});expect(await readFile(join(soda.project,'notes.txt'),'utf8')).toBe('survived normal restart');const staleRead=await page.request.post(soda.url+'/api/v1/files/read',{data:{scope_id:oldScope,path:'notes.txt'}});expect(staleRead.status()).toBe(404);expect(await staleRead.json()).toEqual({error:{code:'file_not_found'}});await openFiles(page);await readNotes(page);await expect(text).toHaveValue('survived normal restart');await text.fill('fresh native ticket');await d.getByRole('button',{name:'保存',exact:true}).click();await settleSave(page,'保存済み');const saves=requests.filter(r=>r.path.endsWith('/save'));expect(saves).toHaveLength(3);expect(saves[0]!.body.document_id).toBe(saves[1]!.body.document_id);expect(saves[0]!.body.document_id).not.toBe(saves[2]!.body.document_id);expect(await readFile(join(soda.project,'notes.txt'),'utf8')).toBe('fresh native ticket');
         |                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              ^
      17 | });
      18 |
        at /workspaces/sodashiitsu-rust/web/tests/files-family.spec.ts:16:1070

    attachment #1: screenshot (image/png) ──────────────────────────────────────────────────────────
    test-results/files-family-family-normal-034b6-eipts-cannot-restart-a-save/test-failed-1.png
    ────────────────────────────────────────────────────────────────────────────────────────────────

    Error Context: test-results/files-family-family-normal-034b6-eipts-cannot-restart-a-save/error-context.md


  1 failed
    tests/files-family.spec.ts:14:1 › family normal native restart retains PJ and workspace UUIDs while volatile scope and receipts cannot restart a save 
  1 passed (5.0s)

```

## 現在の全結合結果
親の追加2caseはpass。actual別workspace publication＋実clipboard＋editor focus/terminal identity/既読ticket維持はbrowser-envelope-fixed.log（同caseはbrowser-final.logでもpass）、normal restart＋旧status/read/save拒否・元file維持＋新ticket保存はbrowser-restart-fixed.log。型検査はintegration/typecheck-final.log。03-uiのproducer/DTO/ownerは不変更のまま、parent追加testの誤った期待値をcurrent契約へ修正した。恒久files configへparent2caseを追加したので、全子完了後のcommitted外部targetで再度起動確認する。

## 重複除外の集計
| scope | unique / 別単位 | 根拠 |
|---|---|---|
| persist + fileCore | 99 Rust（persist65 + Core34） | 01-core/test-result.md/外部committed release99 |
| server | 329 Rust（lib292 + related integration37） | 02-runtime/test-result.md。後のRust product変更無し |
| Vue/consumer | 383（unit358 + browser25） | 03-ui/test-result.md。browserはcurrent22 + 関連3 |
| 全子後の親結合 | 新browser2 | integration/browser-restart-fixed.log等 |
| family union | 813 unique passed | Core34を02の363へ重ねず、各rerun/guard失敗/filteredを加算しない |
| native binary | 3 scenario、別単位 | files lifecycle1 + production HTTP/WS/TLS2 |
| logical negatives | 113 | Core32 + runtime31 + UI50。全てactual named failure/exact復元 |

全体の無関係なtestを理由なく二重実行せず、子で受入済みの不変更Rust/ownerの証拠を再利用する。UI25/親2とCore/runtimeを結ぶcurrent恒久--filesは外部committed targetで再確認する。未確認のotherOS/正式資源・配布更新/上位残機能は下記に残す。

## 全12ACと子が残した穴の照合
| AC | 結合の根拠 |
|---|---|
| AC1 | Core root/path、runtime actual Auth/Source PJepoch/ABA/失効、consumer rawpublication/lease、actualPJ変更・解除/通常restartのservedUI |
| AC2 | persist policy/nlink/mode/NOFOLLOW、Core FS16/values16/doc2のactual逸脱/links/特殊/UTF8/上限、HTTP7のcurrent fixederror、UI strictcodec |
| AC3 | Core有限list/search/softcutoff、provider queue8/IO2/write1/deadline/actualsettlement、UI folder/search/path/line/limited/skippedと既存PTY回帰 |
| AC4 | Core metadata/hash/current/rename/effect、runtime consume-once/journal/cleanup/unknown、実外部競合とlost-save-response/manualstatus/newticket、restart後の旧ID非再作成 |
| AC5 | runtime caller/PJ/stop/commit/StateFiles lease/Server transport stopのactual barrier、actualHTTP取消/volatile ticket/native restart、各privatefixtureとredacted fixederror |
| AC6 | actualprivateFS/明示PJ設定/currentAPI/servedVue7＋親2で日常操作・競合・閉鎖・遅い応答・通常restart |
| AC7 | 113logicalnegative/exact復元、taskchecksと全子cross/freshfinal。親cross/freshfinal/全子後committedsmokeは今から確定 |
| AC-I1 | native dialogからfolder/search/path/line、close/Escape/dirty取消、初期focus/currentfallback |
| AC-I2 | once save/unknown/manualstatus/draft保持/明示再読込・破棄、実競合と確認取消、confirmedSaved後のfresh read |
| AC-I3 | nativeTab/Enter/IME/通常改行・選択、実clipboard貼付/Ctrl-Cmd-S、aria-disabledの実開始guard |
| AC-I4 | read generation/revision/currentSource、lateclose非採用、実通信待機focus・別workspace publication・旧起点消失時fallback |
| AC-I5 | Root managementOpen/choose guardとnative事件非伝播、実browser自身PTY frame非再送、terminal identity/既存app/display回帰 |

## 未検証の穴（現在）
01/02/03の途中記録のFS→runtime→UI穴は上表のactual結合とcurrent契約読解で閉じる。残る受入手続きは親cross/committed外部恒久smoke/fresh final。Git/create/rename/delete、remote/machines/operator/task.prompt/desktop、currentCLI-TUI/残Vue、Windows/macOS正式受入・実機・正式性能・配布更新は上位の未完了として継続する。完全なexternal-writer CAS/ACL-xattrs/電源断保証やsame-user sandboxを追加の保証にしない。

## 全子完了後のcommitted外部起動確認
実commit92d907d81bb86aea805ddade2ff7ba71cc58df52をtrackedcleanな外部worktree/独立targetへcheckoutし、private HOME/PATH/cwd/state/PJ/portsでaidev smokeを実行した。恒久--filesはRust78（Core34＋provider36＋HTTP-stop1＋API7）、実binary lifecycle、served browser24（consumer22＋親2）を成功。本番--serverのHTTP/WS/TLSもGO/exit0。子との再実行を813 uniqueへ重ねない。元26入口configのexactbytes/SHA021d8c2d8686c265f36304dd1b24c0d4983446dd94450d97492b378cd8b93edbをfinally復元し、外部trackedcleanを確認した（external-env.json）。rawはexternal-family-smoke.log。

```text
[17/24] tests/files-ui.spec.ts:40:1 › late read after close never reopens the editor or steals focus and a removed opener uses the live fallback
[18/24] tests/files-ui.spec.ts:43:1 › narrow file dialog keeps dirty confirmation reachable without horizontal overflow
[19/24] tests/files-ui.spec.ts:46:1 › served App missing-project dialog blocks PTY input and restores the file opener
[20/24] tests/files-ui.spec.ts:50:1 › IME composition never saves or exits the editor before committed input
[21/24] tests/files-ui.spec.ts:53:1 › selected content-search line is revealed without moving focus from the chosen result
[22/24] tests/files-ui.spec.ts:56:1 › uncertain save displays its exact known document ID for manual receipt lookup
[23/24] tests/files-ui.spec.ts:60:1 › aria-disabled navigation remains focusable but does not issue another directory request
[24/24] tests/files-ui.spec.ts:63:1 › unavailable refresh never opens a discard prompt for the preserved old draft
  24 passed (25.6s)
$ cd /tmp/soda-native-live-external-omw5fkrr/worktree && ./scripts/smoke --server
native process smoke: serve/ready, CLI+HTTP+WebSocket login/session/state/logout/revocation, no-proxy, private current state, normal restart, offline rotation, duplicate ownership, SIGTERM, crash/restart, invalid nonoverwrite and LAN rejection: pass
native TLS process smoke passed: HTTPS/WSS, trust/hostname, Secure, CLI, revocation, bounded files, restart, stop, non-overwrite, authenticated native workspace/PTY lifecycle
smoke: pass (exit 0, 2 本)
```

Parent cross R1は指摘0。813 unique/113 logicalnegative、nativebinary3 scenarioをscope別に受理し、親fresh finalへ進む。上位残機能/otherOS/正式性能は未完了。

## 親統合の最終判定
全12ACのcurrent PJファイルscopeを受理。813 unique/113 logicalnegative、nativebinary3scenario、全子後committed92d907dの独立target恒久files/browser24/productionHTTP-WS-TLS、parentcross/freshfinal指摘0。local task履歴を保持し、初回引継ぎ/互換code無し。T7/T8全体や上位残機能・otherOS/正式性能の完了ではない。
