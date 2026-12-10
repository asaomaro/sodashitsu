import {afterEach,expect,it,vi} from 'vitest';
import {NativeApps} from './native-apps';
import {appCatalogFixture,appSelectionFixture,rawAppOperationFixture} from '../tests/app-fixtures';
import {appOperation} from '../src/apps';
import {domain,P,T,W} from '../tests/fixtures';
import type {Client,Phase} from '../src/client';
const tick=async()=>{for(let i=0;i<80;i++)await Promise.resolve();};
function deferred<T>(){let resolve!:(value:T)=>void;const promise=new Promise<T>(yes=>{resolve=yes;});return {promise,resolve};}
function saved(id:string){return appOperation({...rawAppOperationFixture('config',id),status:'succeeded',effect:'applied',delivery:'unknown',result_json:JSON.stringify({outcome:{tab_id:T,pane_id:P,instance_id:'66666666-6666-4666-8666-666666666666'},published:true,source_revision:2})},'config');}
const owners:NativeApps[]=[];
afterEach(async()=>{for(const owner of owners.splice(0)){await owner.catalog.dispose();await owner.operations.dispose();}vi.useRealTimers();});
function fixture(){
 vi.useFakeTimers();let connection='first';
 const send=vi.fn(async(id:string,_intent:unknown)=>appOperation(rawAppOperationFixture('config',id),'config'));
 const read=vi.fn(async(id:string,_domain:unknown,_cancelled?:Promise<void>)=>saved(id)),catalog=vi.fn(async()=>appCatalogFixture()),refresh=vi.fn(async()=>{});
 const transport={phase:'ready' as Phase,appGeneration:1,get connectionId(){return connection;},state:domain(),appCatalog:catalog,appMutate:send,appOperation:read,refreshState:refresh};
 const owner=new NativeApps(transport as unknown as Client,()=>true);owners.push(owner);
 return {owner,send,read,catalog,refresh,transport,reconnect(){connection='second';transport.appGeneration++;}};
}
it('keeps confirmed catalogue demand through dialog close and dispatches once',async()=>{
 const f=fixture();f.owner.view(W,true);await tick();let dialog=true;
 const selection=appSelectionFixture(),done=vi.fn();
 const id=f.owner.submit({kind:'create',workspace_id:W,label:'App',selection},()=>true,done,()=>true);
 dialog=false;f.owner.view(W,false);await tick();
 expect(dialog).toBe(false);expect(f.send).toHaveBeenCalledTimes(1);expect(f.send.mock.calls[0]![0]).toBe(id);
 expect(f.owner.catalog.catalog?.workspace_id).toBe(W);
 await vi.advanceTimersByTimeAsync(2000);await tick();expect(f.read).toHaveBeenCalledWith(id,'config',expect.any(Promise));
 expect(f.refresh).toHaveBeenCalledTimes(1);expect(done).toHaveBeenCalledTimes(1);expect(f.send).toHaveBeenCalledTimes(1);
});
it('same-session reconnect reads the existing ID and does not focus an invalidated owner',async()=>{
 const f=fixture();f.owner.view(W,true);await tick();let current=true;const done=vi.fn();
 const id=f.owner.submit({kind:'create',workspace_id:W,label:'App',selection:appSelectionFixture()},()=>true,done,()=>current);
 await tick();f.owner.close();current=false;f.reconnect();f.owner.view(W,true);await tick();
 await vi.advanceTimersByTimeAsync(2000);await tick();
 expect(f.read.mock.calls.some(call=>call[0]===id)).toBe(true);expect(f.send).toHaveBeenCalledTimes(1);expect(done).not.toHaveBeenCalled();
});
it('auth reset discards a late accepted result without replay or state refresh',async()=>{
 const f=fixture(),held=deferred<ReturnType<typeof saved>>();f.send.mockImplementation(()=>held.promise);
 f.owner.view(W,true);await tick();const done=vi.fn(),id=f.owner.submit({kind:'create',workspace_id:W,label:'App',selection:appSelectionFixture()},()=>true,done);
 await tick();f.owner.reset();held.resolve(saved(id));await tick();await vi.advanceTimersByTimeAsync(5000);
 expect(f.owner.operations.get(id)).toBeNull();expect(f.send).toHaveBeenCalledTimes(1);expect(f.read).not.toHaveBeenCalled();expect(f.refresh).not.toHaveBeenCalled();expect(done).not.toHaveBeenCalled();
});
it('ignores a late published result when the user changes selection during state readback',async()=>{
 const f=fixture(),held=deferred<void>();f.refresh.mockImplementation(()=>held.promise);
 f.owner.view(W,true);await tick();let current=true;const done=vi.fn();
 f.owner.submit({kind:'create',workspace_id:W,label:'App',selection:appSelectionFixture()},()=>true,done,()=>current);
 await tick();await vi.advanceTimersByTimeAsync(2000);await tick();expect(f.refresh).toHaveBeenCalledTimes(1);
 current=false;held.resolve();await tick();expect(done).not.toHaveBeenCalled();expect(f.send).toHaveBeenCalledTimes(1);
});
it('holds perspective controls through write, readback and current catalogue refresh',async()=>{
 const f=fixture(),sent=deferred<ReturnType<typeof saved>>(),readback=deferred<void>(),fresh=deferred<ReturnType<typeof appCatalogFixture>>();
 const revised=appCatalogFixture();revised.source_revision=2;
 f.send.mockImplementation(()=>sent.promise);f.refresh.mockImplementation(()=>readback.promise);
 f.catalog.mockResolvedValueOnce(appCatalogFixture()).mockImplementationOnce(()=>fresh.promise);
 f.owner.view(W,true);await tick();
 const id=f.owner.submit({kind:'set_perspective',tab_id:T,perspective:'terminal'},()=>true);
 try {
 expect(f.owner.perspectiveChanging).toBe(true);
 expect(()=>f.owner.submit({kind:'set_perspective',tab_id:T,perspective:'app'},()=>true)).toThrowError(expect.objectContaining({code:'busy'}));
 await tick();
 sent.resolve(appOperation({...rawAppOperationFixture('config',id),status:'succeeded',effect:'applied',delivery:'unknown',result_json:JSON.stringify({outcome:{updated:true},published:true,source_revision:2})},'config'));
 await tick();expect(f.owner.perspectiveChanging).toBe(true);expect(f.refresh).toHaveBeenCalledTimes(1);
 readback.resolve();await tick();
 // Pending ends after readback, but the UI remains disabled until the new catalogue arrives.
 expect(f.owner.perspectiveChanging).toBe(false);expect(f.owner.catalog.catalog).toBeNull();
 await vi.advanceTimersByTimeAsync(2000);await tick();expect(f.owner.catalog.catalog).toBeNull();
 fresh.resolve(revised);await tick();expect(f.owner.catalog.catalog?.source_revision).toBe(2);expect(f.send).toHaveBeenCalledTimes(1);
 } finally {sent.resolve(appOperation({...rawAppOperationFixture('config',id),status:'succeeded',effect:'applied',delivery:'unknown',result_json:JSON.stringify({outcome:{updated:true},published:true,source_revision:2})},'config'));readback.resolve();fresh.resolve(revised);}
});
