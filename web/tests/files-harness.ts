import {expect,type Page} from '@playwright/test';
import {mkdir,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {login,create,type Harness} from './harness';
export const fileDialog=(page:Page)=>page.getByRole('dialog',{name:'プロジェクトのファイル',exact:true});
export async function privateFiles(soda:Harness){const home=join(soda.directory,'home');await mkdir(home,{mode:0o700});await soda.stop();await soda.start({HOME:home,PATH:'/usr/bin:/bin',LANG:'C.UTF-8',TMPDIR:soda.directory},soda.directory);}
export async function configuredFiles(page:Page,soda:Harness){
 await writeFile(join(soda.project,'notes.txt'),'first\n日本語\n',{mode:0o640});await mkdir(join(soda.project,'folder'));await writeFile(join(soda.project,'folder/second.txt'),'second\n',{mode:0o600});
 await login(page,soda);await create(page,soda);await page.getByRole('button',{name:'アプリ/ビュー',exact:true}).click();const manager=page.getByRole('dialog',{name:'アプリ/ビュー',exact:true});await expect(manager.getByLabel('プロジェクトフォルダ（空欄で解除）',{exact:true})).toBeVisible();await manager.getByLabel('プロジェクトフォルダ（空欄で解除）',{exact:true}).fill(soda.project);await manager.getByRole('button',{name:'プロジェクトの変更を確認',exact:true}).click();await expect(manager.getByRole('button',{name:'取消',exact:true})).toBeFocused();await manager.getByRole('button',{name:'確認した操作を実行',exact:true}).click();await expect(manager.getByText('ワークスペース:',{exact:false})).toContainText('プロジェクト: '+soda.project);await manager.getByRole('button',{name:'閉じる',exact:true}).click();
 await openFiles(page);
}
export async function openFiles(page:Page,available=true){await page.getByRole('button',{name:'ファイル',exact:true}).click();await expect(fileDialog(page).getByRole('heading',{name:'プロジェクトのファイル',exact:true})).toBeFocused();await expect(fileDialog(page).getByRole('button',{name:'ファイル: notes.txt',exact:true})).toBeVisible();if(available)await expect(fileDialog(page).getByRole('button',{name:'ファイル: notes.txt',exact:true})).toBeEnabled();}
export async function readNotes(page:Page){await fileDialog(page).getByRole('button',{name:'ファイル: notes.txt',exact:true}).click();await expect(fileDialog(page).getByLabel('ファイル本文',{exact:true})).toBeVisible();}
export async function settleSave(page:Page,terminal:string){
 const d=fileDialog(page),record=d.getByRole('region',{name:'ファイル保存の結果',exact:true});
 // These are explicit browser clicks, never product polling or a resend.
 for(let i=0;i<6;i++){if((await record.innerText()).includes(terminal))break;await expect(d.getByRole('button',{name:'結果を確認',exact:true})).toBeEnabled();await d.getByRole('button',{name:'結果を確認',exact:true}).click();await expect(record.getByRole('status')).not.toHaveText('送信済み・応答待ち');}
 await expect(record).toContainText(terminal);return record;
}
