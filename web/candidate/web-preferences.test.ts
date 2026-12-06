import { describe, expect, it, vi } from 'vitest';
import type { Client } from '../src/client';
import { WebPreferencesController } from './web-preferences';
import { webPreferences } from '../src/web-preferences';

const tick = async () => { await Promise.resolve(); await Promise.resolve(); await Promise.resolve(); };
describe('shared web preferences', () => {
  it('rejects unknown fields and malformed typed snapshot values', () => {
    expect(() => webPreferences({ revision: null, values: { unknown: true } })).toThrow();
    expect(() => webPreferences({ revision: null, values: { themeAuto: 'yes' } })).toThrow();
    expect(webPreferences({ revision: null, values: { themeAuto: false } }).values).toEqual({ themeAuto: false });
  });
  it('reads empty state without seeding, sends only explicit shared values, and resets explicitly', async () => {
    const client = { phase: 'ready', connectionId: 'c', getWebPreferences: vi.fn(async () => ({ revision: null, values: {} })),
      patchWebPreferences: vi.fn(async () => ({ revision: 'r', values: { theme: 'nord' } })) } as unknown as Client;
    const apply = vi.fn(), notice = vi.fn(), controller = new WebPreferencesController(client, apply, notice);
    controller.open(); await tick();
    expect(client.patchWebPreferences).not.toHaveBeenCalled();
    controller.write({ theme: 'nord', sidebarWidth: 300, tabBarAlways: undefined }); await tick();
    expect(client.patchWebPreferences).toHaveBeenCalledWith({ expected_revision: null, set: { theme: 'nord' }, reset: ['tabBarAlways'] });
    expect(apply).toHaveBeenLastCalledWith({ theme: 'nord' }, false);
  });

  it('does not replay a rejected save and discards the old connection result', async () => {
    let reject!: (reason: unknown) => void;
    const pending = new Promise<never>((_, fail) => { reject = fail; });
    const client = { phase: 'ready', connectionId: 'old', getWebPreferences: vi.fn(async () => ({ revision: null, values: {} })),
      patchWebPreferences: vi.fn(() => pending) } as unknown as Client;
    const apply = vi.fn(), notice = vi.fn(), controller = new WebPreferencesController(client, apply, notice);
    controller.open(); await tick(); controller.write({ theme: 'nord' });
    controller.close(); (client as unknown as { connectionId: string }).connectionId = 'new';
    reject(new Error('lost')); await tick();
    expect(client.patchWebPreferences).toHaveBeenCalledTimes(1);
    expect(apply).toHaveBeenCalledTimes(1);
    expect(notice).toHaveBeenCalled();
  });
});

it('validates the native viewer catalogue with exact fields, IDs, labels and limits',()=>{
 const id=(n:number)=>`10000000-0000-4000-8000-${n.toString(16).padStart(12,'0')}`;
 const row=(n:number)=>({id:id(n),machineId:'local',workspaceId:id(400),kind:'web-preview',label:'preview'});
 const read=(viewerTabs:unknown)=>webPreferences({revision:null,values:{viewerTabs}});
 expect(read([]).values.viewerTabs).toEqual([]);
 expect(read(Array.from({length:128},(_,i)=>row(i+1))).values.viewerTabs).toHaveLength(128);
 expect(()=>read(Array.from({length:129},(_,i)=>row(i+1)))).toThrow();
 expect(()=>read([row(1),row(1)])).toThrow();
 for(const field of ['id','machineId','workspaceId','kind','label']){
  const missing:Record<string,unknown>={...row(1)};delete missing[field];expect(()=>read([missing])).toThrow();
 }
 for(const invalid of [
  {...row(1),extra:true},{...row(1),id:'00000000-0000-0000-0000-000000000000'},
  {...row(1),workspaceId:'20000000-0000-4000-8000-00000000000A'},
  {...row(1),machineId:'invalid'},{...row(1),kind:'other'},
  {...row(1),label:' \ufeff\t'},{...row(1),label:'bad\u0085text'},
  {...row(1),label:'😀'.repeat(61)},{...row(1),label:'\ud800'},
 ]) expect(()=>read([invalid])).toThrow();
 for(const kind of ['web-preview','desktop','vscode']){
  const input={...row(1),kind,machineId:id(8),label:'😀'.repeat(60)};
  expect(read([input]).values.viewerTabs).toEqual([input]);
 }
});

it('serializes viewer changes with the same CAS writer as ordinary preferences',async()=>{
 const firstId='10000000-0000-4000-8000-000000000001',secondId='10000000-0000-4000-8000-000000000002',workspace='20000000-0000-4000-8000-000000000001';
 const row=(id:string)=>({id,machineId:'local',workspaceId:workspace,kind:'web-preview' as const,label:'test'});
 let finish!:(v:any)=>void,finishSecond!:(v:any)=>void;
 const pending=new Promise(resolve=>{finish=resolve;}),pendingSecond=new Promise(resolve=>{finishSecond=resolve;});
 const patch=vi.fn().mockReturnValueOnce(pending).mockReturnValueOnce(pendingSecond).mockResolvedValueOnce({revision:'r4',values:{theme:'nord',viewerTabs:[row(firstId),row(secondId)]}});
 const client={phase:'ready',connectionId:'root',getWebPreferences:vi.fn(async()=>({revision:'r1',values:{viewerTabs:[]}})),patchWebPreferences:patch} as unknown as Client;
 const controller=new WebPreferencesController(client,vi.fn(),vi.fn());controller.open();await tick();
 const first=controller.viewerCatalog.mutate(rows=>[...rows,row(firstId)]);
 const second=controller.viewerCatalog.mutate(rows=>[...rows,row(secondId)]);controller.write({theme:'nord'});
 expect(patch).toHaveBeenCalledTimes(1);expect(patch.mock.calls[0]![0].expected_revision).toBe('r1');
 finish({revision:'r2',values:{viewerTabs:[row(firstId)]}});await first;await tick();
 expect(patch).toHaveBeenCalledTimes(2);expect(patch.mock.calls[1]![0].expected_revision).toBe('r2');
 finishSecond({revision:'r3',values:{viewerTabs:[row(firstId),row(secondId)]}});
 await expect(second).resolves.toEqual([row(firstId),row(secondId)]);await tick();
 expect(patch).toHaveBeenCalledTimes(3);expect(patch.mock.calls[2]![0].expected_revision).toBe('r3');controller.close();
});

it('never replays a conflicted or lost viewer write and rereads shared state',async()=>{
 const row={id:'10000000-0000-4000-8000-000000000001',machineId:'local',workspaceId:'20000000-0000-4000-8000-000000000001',kind:'web-preview' as const,label:'test'};
 for(const code of ['conflict','outcome_unknown']){
  const get=vi.fn(async()=>({revision:'r1',values:{viewerTabs:[]}}));
  const patch=vi.fn(async()=>{throw new (await import('../src/client')).OperationError(code);});
  const c=new WebPreferencesController({phase:'ready',connectionId:'root',getWebPreferences:get,patchWebPreferences:patch} as unknown as Client,vi.fn(),vi.fn());
  c.open();await tick();await expect(c.viewerCatalog.mutate(rows=>[...rows,row])).rejects.toMatchObject({code});await tick();
  expect(patch).toHaveBeenCalledTimes(1);expect(get.mock.calls.length).toBeGreaterThanOrEqual(2);c.close();
 }
});

it('retires a pending viewer operation on root logout and ignores its late successful response',async()=>{
 const row={id:'10000000-0000-4000-8000-000000000001',machineId:'local',workspaceId:'20000000-0000-4000-8000-000000000001',kind:'web-preview' as const,label:'test'};
 let finish!:(v:any)=>void;const pending=new Promise(resolve=>{finish=resolve;});const apply=vi.fn();
 const client={phase:'ready',connectionId:'root',getWebPreferences:vi.fn(async()=>({revision:null,values:{}})),patchWebPreferences:vi.fn(()=>pending)} as unknown as Client;
 const c=new WebPreferencesController(client,apply,vi.fn());c.open();await tick();const seen:unknown[]=[];c.viewerCatalog.observe(rows=>seen.push(rows));
 const result=c.viewerCatalog.mutate(rows=>[...rows,row]);c.close();await expect(result).rejects.toMatchObject({code:'outcome_unknown'});
 finish({revision:'r2',values:{viewerTabs:[row]}});await tick();expect(seen.at(-1)).toBeNull();expect(client.patchWebPreferences).toHaveBeenCalledTimes(1);
});

it('accepts equivalent viewer rows when persisted JSON object keys return in another order',async()=>{
 const row={id:'10000000-0000-4000-8000-000000000001',machineId:'local',workspaceId:'20000000-0000-4000-8000-000000000001',kind:'web-preview' as const,label:'test'};
 const reordered={id:row.id,kind:row.kind,label:row.label,machineId:row.machineId,workspaceId:row.workspaceId};
 const patch=vi.fn(async()=>({revision:'r2',values:{viewerTabs:[reordered]}}));
 const client={phase:'ready',connectionId:'root',getWebPreferences:vi.fn(async()=>({revision:'r1',values:{}})),patchWebPreferences:patch} as unknown as Client;
 const controller=new WebPreferencesController(client,vi.fn(),vi.fn());controller.open();await tick();
 await expect(controller.viewerCatalog.mutate(rows=>[...rows,row])).resolves.toEqual([row]);
 expect(patch).toHaveBeenCalledTimes(1);controller.close();
});
