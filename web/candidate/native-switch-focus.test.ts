import {expect,it,vi} from 'vitest';
import {focusSelectedTarget} from './native-switch-focus';
it('applies a validated selection before async work and never reselects on its late completion',async()=>{
 let complete!:()=>void,selected='old';const pending=new Promise<void>(resolve=>{complete=resolve;});
 const edit=vi.fn(()=>pending),refresh=vi.fn(async()=>{}),apply=vi.fn(()=>{selected='target';});
 focusSelectedTarget(()=>true,apply,edit,refresh,()=>{});
 expect(selected).toBe('target');expect(apply).toHaveBeenCalledOnce();
 selected='new viewer';complete();await pending;await Promise.resolve();
 expect(selected).toBe('new viewer');expect(apply).toHaveBeenCalledOnce();expect(refresh).toHaveBeenCalledOnce();
});
it('does not refresh or report after the target connection retires',async()=>{
 let complete!:()=>void,current=true;const pending=new Promise<void>(resolve=>{complete=resolve;});
 const refresh=vi.fn(async()=>{}),report=vi.fn();focusSelectedTarget(()=>current,()=>{},()=>pending,refresh,report);
 current=false;complete();await pending;await Promise.resolve();expect(refresh).not.toHaveBeenCalled();expect(report).not.toHaveBeenCalled();
});
