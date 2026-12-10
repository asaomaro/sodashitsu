import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createPinia, setActivePinia } from 'pinia';
import { NOTIFY_HISTORY_STORAGE_KEY, useNotificationsStore } from '../adopted/packages/web/src/store/notifications';
const id=(n:number)=>`00000000-0000-4000-8000-${String(n).padStart(12,'0')}`;
const notice=(n:number)=>({workspace_id:id(1),pane_id:id(n+10),run_id:id(n+100),notice_id:id(n+200),kind:'waiting' as const});
const entry=(n:number,at=Date.now())=>{const v=notice(n);return {key:v.notice_id,paneId:v.pane_id,kind:'blocked' as const,label:'title',at,reason:'dismissed' as const,notice:v};};
describe('native history storage',()=>{
  beforeEach(()=>{const values=new Map<string,string>();vi.stubGlobal('localStorage',{getItem:(k:string)=>values.get(k)??null,setItem:(k:string,v:string)=>values.set(k,v)});setActivePinia(createPinia());});
  it('keeps the newest per pane, fifty rows and seven days with explicit Notice',()=>{
    const now=Date.now();
    const store=useNotificationsStore();store.addHistory(entry(1,now-8*86400000));
    for(let n=1;n<=51;n++)store.addHistory(entry(n,now+n));
    expect(store.history.length).toBe(50);expect(store.history.at(-1)?.notice.notice_id).toBe(id(251));
    expect(localStorage.getItem(NOTIFY_HISTORY_STORAGE_KEY)).not.toContain('instanceId');
    store.reconcileHistory(n=>n.notice_id===id(251));expect(store.history).toHaveLength(1);
  });
});
