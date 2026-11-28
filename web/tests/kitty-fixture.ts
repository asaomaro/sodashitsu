import { readFile, readdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { expect, type Locator, type Page } from '@playwright/test';
import { root } from './harness';

export async function program(path:string, logdir:string, side='A') {
  let text=await readFile(join(root,'scripts/machine_kitty_pty.py'),'utf8');
  for(const [key,value] of Object.entries({FIXTURE_SIDE:side,FIXTURE_CHAFA:process.env.SODA_TEST_CHAFA,FIXTURE_LIBS:process.env.SODA_TEST_CHAFA_LIBS,FIXTURE_LOGDIR:logdir})) {
    if(!value || (key!=='FIXTURE_SIDE' && !value.startsWith('/')) || value.includes("'")) throw Error(`invalid ${key}`);
    text=text.replaceAll(key,value);
  }
  await writeFile(path,text,{mode:0o700});
}
export async function sample(logdir:string,side:string,nonce:string,count:number,held=false) {
  const path=join(logdir,`${side}-${nonce}-${held?'held-':''}${count}.json`);
  return JSON.parse(await readFile(path,'utf8')) as {center:number[];winsize:number[];width:number;height:number;exit:number};
}
export async function pixel(page:Page,tile:Locator):Promise<number[]> {
  const bytes=(await tile.screenshot()).toString('base64');
  return page.evaluate(async data=>{const img=await createImageBitmap(new Blob([Uint8Array.from(atob(data),c=>c.charCodeAt(0))],{type:'image/png'}));
    const canvas=document.createElement('canvas');canvas.width=img.width;canvas.height=img.height;const ctx=canvas.getContext('2d')!;ctx.drawImage(img,0,0);img.close();return Array.from(ctx.getImageData(Math.floor(canvas.width/2),Math.floor(canvas.height/2),1,1).data);},bytes);
}
export async function painted(page:Page,tile:Locator,logdir:string,side:string,nonce:string,count:number,held=false) {
  await expect.poll(async()=>!!await sample(logdir,side,nonce,count,held).catch(()=>null)).toBe(true);
  const expected=await sample(logdir,side,nonce,count,held);
  expect(expected.exit).toBe(0);expect(expected.winsize.every(n=>n>0)).toBe(true);
  await expect(tile).toHaveCSS('opacity','1');
  await expect.poll(()=>pixel(page,tile).catch(()=>[])).toEqual(expected.center);
}

export async function records(logdir:string,side:string) {
 const names=(await readdir(logdir)).filter(f=>f.startsWith(side+'-')&&f.endsWith('.jsonl'));
 return (await Promise.all(names.map(async name=>(await readFile(join(logdir,name),'utf8')).trim().split('\n').filter(Boolean).map(line=>JSON.parse(line))))).flat();
}

export async function waitCommit(received:Record<string,any>[],sent:Record<string,any>[],start:number,pane:string,run:string,marker:string,graphics:boolean) {
 const row=()=>received.slice(start).find(v=>v.event==='terminal_rows'&&v.pane_id===pane&&v.run_id===run&&v.rows?.some((r:{text:string})=>r.text.includes(marker)));
 await expect.poll(()=>!!row()).toBe(true);
 const commit=()=>received.slice(start).find(v=>v.event==='terminal_commit'&&v.pane_id===pane&&v.run_id===run&&BigInt(v.sequence)>=BigInt(row()!.sequence)&&(!graphics||(v.graphics?.assets?.length>0&&v.graphics?.rows?.length>0)));
 await expect.poll(()=>!!commit()).toBe(true);
 await expect.poll(()=>sent.some(v=>v.method==='pane_ack'&&v.params?.pane_id===pane&&v.params?.run_id===run&&v.params?.sequence===commit()!.sequence)).toBe(true);
}

export async function visibleBounds(locator:Locator) {
  const result:{box:Awaited<ReturnType<Locator['boundingBox']>>}={box:null};
  await expect.poll(async()=>{
    result.box=await locator.boundingBox();
    return !!result.box && result.box.width>0 && result.box.height>0;
  }).toBe(true);
  if(!result.box) throw Error('visible element has no bounds');
  return result.box;
}
