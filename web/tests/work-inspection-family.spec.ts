// Parent acceptance after all three child reviews: actual global FS roots,
// Source/revision, authenticated service, owned runtime and served Vue consumer.
import {expect} from '@playwright/test';
import {mkdir,writeFile,rename} from 'node:fs/promises';
import {join} from 'node:path';
import {test,configuredWork,openWork,workDialog,exampleButton,workText} from './work-inspection-harness';
import {frames,state,status} from './harness';
test('family global body stays bound to the physical PJ even when Source path and revision do not change',async({page,soda})=>{
 const wire=frames(page),catalogues:string[]=[];page.on('response',async r=>{if(r.url().endsWith('/api/v1/work/inspect')&&r.ok())catalogues.push((await r.json()).catalogue_id);});await configuredWork(page,soda,false);
 const directory=join(soda.directory,'home/.agents/skills/global');await mkdir(directory,{recursive:true});const text='---\nname: global\ndescription: private user candidate\n---\nprivate global body\n';await writeFile(join(directory,'SKILL.md'),text);await openWork(page);
 const d=workDialog(page),global=d.getByRole('button',{name:/^スキル: global · ユーザー/});await expect(global).toBeVisible();await global.click();const body=d.getByLabel('参照本文',{exact:true});await expect(body).toHaveValue(text);
 const snapshot=await state(page,soda),workspace=snapshot.snapshot.workspaces[0]!,pane=workspace.tabs[0]!.panes[0]!.id,run=(await status(page,soda,pane)).run_id,connection=String(wire.received.find(f=>f.event==='welcome')!.connection_id),headers={'Soda-Connection-Id':connection};
 const before=await page.request.post(soda.url+'/api/v1/apps/catalog',{headers,data:{workspace_id:workspace.id}});expect(before.status()).toBe(200);const revision=(await before.json()).source_revision;
 await rename(soda.project,soda.project+'-original');await mkdir(soda.project);await mkdir(join(soda.project,'.git'));await writeFile(join(soda.project,'AGENTS.md'),'replacement project rule\n');
 const after=await page.request.post(soda.url+'/api/v1/apps/catalog',{headers,data:{workspace_id:workspace.id}});expect(after.status()).toBe(200);expect((await after.json()).source_revision).toEqual(revision);await expect(d).toContainText('プロジェクト: '+soda.project);
 await d.getByRole('button',{name:'一覧に戻る',exact:true}).click();await global.click();await expect(d.getByRole('alert')).toContainText('work_changed');await expect(body).toHaveCount(0);await expect(global).toHaveCount(0);expect(catalogues).toHaveLength(1);
 await d.getByRole('button',{name:'一覧を更新',exact:true}).click();await expect(global).toBeVisible();await global.click();await expect(body).toHaveValue(text);expect(catalogues).toHaveLength(2);expect(catalogues[1]).not.toBe(catalogues[0]);expect((await status(page,soda,pane)).run_id).toBe(run);const current=(await state(page,soda)).snapshot.workspaces[0]!;expect(current.id).toBe(workspace.id);expect(current.project_dir).toBe(soda.project);
});
test('family later explicit engine root and rule priority invalidate old skill reads and manual refresh observes actual rules',async({page,soda})=>{
 await configuredWork(page,soda,false);const codex=join(soda.directory,'codex');await rename(codex,codex+'-original');let inspections=0;page.on('request',r=>{if(r.url().endsWith('/api/v1/work/inspect'))inspections++;});await openWork(page);const d=workDialog(page),body=d.getByLabel('参照本文',{exact:true});await expect(d.getByRole('button',{name:/^規約: .*エージェント設定/})).toHaveCount(0);await exampleButton(page).click();await expect(body).toHaveValue(workText.replace(/\r\n/g,'\n'));
 await mkdir(codex);await writeFile(join(codex,'AGENTS.md'),'later private engine rule\n');await d.getByRole('button',{name:'一覧に戻る',exact:true}).click();await exampleButton(page).click();await expect(d.getByRole('alert')).toContainText('work_changed');await expect(body).toHaveCount(0);expect(inspections).toBe(1);
 await d.getByRole('button',{name:'一覧を更新',exact:true}).click();const engine=d.getByRole('button',{name:'規約: AGENTS.md · エージェント設定',exact:true});await expect(engine).toBeVisible();await engine.click();await expect(body).toHaveValue('later private engine rule\n');expect(inspections).toBe(2);
 await writeFile(join(codex,'AGENTS.override.md'),'private engine override\n');await d.getByRole('button',{name:'一覧に戻る',exact:true}).click();await exampleButton(page).click();await expect(d.getByRole('alert')).toContainText('work_changed');await expect(body).toHaveCount(0);expect(inspections).toBe(2);
 await d.getByRole('button',{name:'一覧を更新',exact:true}).click();await expect(engine).toHaveCount(0);const override=d.getByRole('button',{name:'規約: AGENTS.override.md · エージェント設定',exact:true});await expect(override).toBeVisible();await override.click();await expect(body).toHaveValue('private engine override\n');expect(inspections).toBe(3);
});
