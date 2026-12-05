import {expect, type Route} from '@playwright/test';
import {test} from './work-inspection-harness';
import {activePane,create,frames,input,login,output,state} from './harness';

// The browser observes the real Apply and Verify responses. State is changed
// through the normal HTTP operation, and only the response delivery is held.
test('verify failure remains recoverable when status observation loses its connection',async({page,soda})=>{
 test.setTimeout(90_000);
 const wire=frames(page);let disconnect:(()=>void)|undefined;
 await page.routeWebSocket('**/api/v1/ws',route=>{const server=route.connectToServer();disconnect=()=>{void route.close({code:1001});};route.onMessage(m=>server.send(m));server.onMessage(m=>route.send(m));});
 await login(page,soda);await create(page,soda,'/bin/cat');
 await input(page).pressSequentially('ARRANGE_RECOVERY_SOURCE');await input(page).press('Enter');await expect(output(page)).toContainText('ARRANGE_RECOVERY_SOURCE');
 const source=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id;
 const split=await page.request.post(soda.url+'/api/v1/workspace-operations',{data:{op:'split_pane',pane_id:source,direction:'right',ratio:0.5,cwd:soda.project,shell:'/bin/cat'}});expect(split.status()).toBe(200);const peer=(await split.json() as {pane_id:string}).pane_id;
 const pane=(id:string)=>page.locator(`.pane-surface[data-pane-id="${id}"]`);
 await expect(page.locator('.pane-surface')).toHaveCount(2);await expect(pane(source).locator('.xterm-accessibility-tree')).toContainText('ARRANGE_RECOVERY_SOURCE');
 await pane(source).getByRole('button',{name:`端末 ${source.slice(0,8)} を選択`,exact:true}).click();await expect(activePane(page)).toHaveAttribute('data-pane-id',source);await expect(input(page)).toBeFocused();
 const dialog=page.getByRole('dialog',{name:'端末の配置を変える',exact:true}),button=(name:string)=>dialog.getByRole('button',{name,exact:true});let applies=0,verifies=0,verifyRejected=false;
 await page.route('**/api/v1/terminal/arrange-pane',async route=>{const op=route.request().postDataJSON().op;if(op==='apply'){applies++;const response=await route.fetch();expect(response.status()).toBe(200);await route.abort('failed');}else if(op==='verify'){verifies++;const response=await route.fetch();expect(response.status()).toBe(409);verifyRejected=true;await route.fulfill({response});}else await route.continue();});
 await page.locator('[data-arrangement-opener]').click();await expect(dialog.getByRole('heading')).toBeFocused();await expect(dialog.getByLabel(/^相手(?:\s|$)/)).toBeVisible();await dialog.getByLabel(/^相手(?:\s|$)/).selectOption(peer);await button('確認へ').click();await expect(button('戻る')).toBeFocused();await button('配置を変える').click();await expect(dialog).toContainText('結果は不明です');expect(applies).toBe(1);
 const zoom=await page.request.post(soda.url+'/api/v1/workspace-operations',{data:{op:'zoom_pane',pane_id:source,enabled:true}});expect(zoom.status()).toBe(200);await expect(page.locator('.pane-surface')).toHaveCount(1);
 let release!:()=>void,entered!:()=>void;const gate=new Promise<void>(yes=>{release=yes;}),held=new Promise<void>(yes=>{entered=yes;});let captured=false;
 const statusHandler=async(route:Route)=>{if(!verifyRejected||captured){await route.continue();return;}captured=true;const response=await route.fetch();expect(response.status()).toBe(200);entered();await gate;try{await route.fulfill({response});}catch{/* Closing a connection can cancel the browser request. */}};
 await page.route(`**/api/v1/panes/${source}/status`,statusHandler);
 try{
  await button('結果を確認').click();await held;expect(verifies).toBe(1);const welcomes=wire.received.filter(f=>f.event==='welcome').length;disconnect!();await expect.poll(()=>wire.received.filter(f=>f.event==='welcome').length).toBeGreaterThan(welcomes);await expect(page.locator('.connection')).toHaveText('接続済み');release();
  await expect(dialog).toContainText('結果はまだ不明です');await expect(button('結果を確認')).toBeEnabled();expect(applies).toBe(1);expect(verifies).toBe(1);
 }finally{release();await page.unroute(`**/api/v1/panes/${source}/status`,statusHandler);}
});
