import {expect,type Locator} from '@playwright/test';
const rows=(dialog:Locator)=>dialog.getByRole('region',{name:'表示操作の結果',exact:true}).filter({hasText:'表示設定 ·'});
export async function waitPolicyResult(dialog:Locator,id:string,enabled:boolean):Promise<string>{
 const result=rows(dialog).filter({hasText:id});
 await expect(result).toHaveCount(1);await expect(result.getByRole('status')).toHaveText('表示設定 · 完了');
 await expect(result).toContainText('処理の反映: 反映済み');await expect(result).toContainText(`保存したスクリプト表示: ${enabled?'許可':'禁止'}`);
 return result.locator('[data-display-operation]').innerText();
}
export async function submitPolicy(dialog:Locator,enabled:boolean):Promise<string>{
 const previous=new Set(await rows(dialog).locator('[data-display-operation]').allTextContents());
 await dialog.getByRole('button',{name:'確認した設定を保存'}).click();let id:string|undefined;
 await expect.poll(async()=>{const added=(await rows(dialog).locator('[data-display-operation]').allTextContents()).filter(id=>!previous.has(id));if(added.length===1)id=added[0];return added.length;}).toBe(1);
 return waitPolicyResult(dialog,id!,enabled);
}
