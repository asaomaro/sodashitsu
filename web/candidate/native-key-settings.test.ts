import { afterEach, describe, expect, it, vi } from 'vitest';
import type { DirectTerminal as Terminal } from '../src/direct-terminal';
import type { ConnectionPort, KeyRouter } from '@sodashitsu/client-core';
import { KeyInputController } from '../adopted/packages/web/src/keys/KeyInputController';

afterEach(()=>vi.unstubAllGlobals());
function fixture() {
  const textarea=new EventTarget();vi.stubGlobal('document',{activeElement:textarea});
  let handler!:(event:KeyboardEvent)=>boolean;
  const term={textarea,attachCustomKeyEventHandler:(fn:(event:KeyboardEvent)=>boolean)=>{handler=fn;}} as unknown as Terminal;
  const router={onModeChange:()=>{},directActionOf:(key:{key:string;ctrl:boolean})=>key.key==='v'&&key.ctrl?{type:'pasteImage'}:undefined,handle:(key:{type:string;key:string;ctrl:boolean})=>
    key.type==='keydown'&&key.key==='s'?{kind:'action',action:{type:'settings'}}:
      key.type==='keydown'&&key.key==='v'&&key.ctrl?{kind:'action',action:{type:'pasteImage'}}:
      key.type==='keydown'&&key.key==='x'?{kind:'action',action:{type:'zoom'}}:{kind:'pass'}} as unknown as KeyRouter;
  const run=vi.fn(),controller=new KeyInputController(router,{} as ConnectionPort);
  controller.bind({action:{run},focus:{focusedPaneId:()=> 'pane'},mode:{onModeChange:()=>{}}});
  let valid=true;controller.setTerminalActionGuard(()=>()=>valid);
  const attachment=controller.attach(term,'pane');
  const event=(type:string,key='s',code='KeyS',trusted=true,repeat=false)=>{
    const preventDefault=vi.fn();const input={type,key,code,isTrusted:trusted,repeat,isComposing:false,keyCode:83,ctrlKey:false,altKey:false,shiftKey:false,metaKey:false,preventDefault};
    return {result:handler(input as unknown as KeyboardEvent),preventDefault};
  };
  return {event,run,textarea,attachment,controller,invalidate:()=>{valid=false;}};
}
describe('terminal settings key release',()=>{
  it('consumes keydown and opens only after the same trusted physical keyup',()=>{
    const f=fixture();const down=f.event('keydown');expect(down.result).toBe(false);expect(down.preventDefault).toHaveBeenCalledOnce();expect(f.run).not.toHaveBeenCalled();
    f.event('keyup','x','KeyX');expect(f.run).not.toHaveBeenCalled();
    const up=f.event('keyup');expect(up.result).toBe(false);expect(up.preventDefault).toHaveBeenCalledOnce();expect(f.run).toHaveBeenCalledExactlyOnceWith({type:'settings'});
  });
  it('cancels pending settings on blur, disposal, or a stale connection guard',()=>{
    const f=fixture();f.event('keydown');f.textarea.dispatchEvent(new Event('blur'));f.event('keyup');expect(f.run).not.toHaveBeenCalled();
    f.event('keydown');f.invalidate();f.event('keyup');expect(f.run).not.toHaveBeenCalled();
    const g=fixture();g.event('keydown');g.attachment.dispose();g.event('keyup');expect(g.run).not.toHaveBeenCalled();
  });
  it('does not accept synthetic releases and leaves other terminal actions immediate',()=>{
    const f=fixture();f.event('keydown');f.event('keyup','s','KeyS',false);expect(f.run).not.toHaveBeenCalled();
    f.event('keydown','x','KeyX');expect(f.run).toHaveBeenCalledExactlyOnceWith({type:'zoom'});
  });
  it('keeps the injected extra-key path immediate',()=>{
    const f=fixture();f.controller.injectKey({key:'s',code:'KeyS',ctrl:false,alt:false,shift:false,meta:false,type:'keydown',composing:false});
    expect(f.run).toHaveBeenCalledExactlyOnceWith({type:'settings'});
  });
  it('passes the source pending modifier to the image action without changing the physical event',()=>{
    const f=fixture(),fromKey=vi.fn((..._args:unknown[])=>{});f.controller.bind({action:{run:f.run},focus:{focusedPaneId:()=> 'pane'},mode:{onModeChange:()=>{}},imagePaste:{fromKey,pasteClipboard(){}}});
    f.controller.setPendingModifier({ctrl:true,alt:false});f.event('keydown','v','KeyV');
    expect(fromKey).toHaveBeenCalledOnce();expect(fromKey.mock.calls[0]![1]).toBe('\x16');
    expect((fromKey.mock.calls[0]![2] as {ctrlKey:boolean}).ctrlKey).toBe(false);expect((fromKey.mock.calls[0]![3] as {ctrl:boolean}).ctrl).toBe(true);
  });
  it('opens global settings without requiring a running terminal',()=>{
    const f=fixture();f.controller.setTerminalActionGuard(()=>()=>true);
    f.event('keydown');f.event('keyup');expect(f.run).toHaveBeenCalledExactlyOnceWith({type:'settings'});
  });
  it('passes only unhandled terminal keys to the native encoder',()=>{
    const f=fixture(),pass=vi.fn(()=>false);f.controller.setTerminalPassHandler(pass);
    f.event('keydown','x','KeyX');expect(f.run).toHaveBeenCalledWith({type:'zoom'});expect(pass).not.toHaveBeenCalled();
    f.event('keydown','a','KeyA');expect(pass).toHaveBeenCalledOnce();
  });
});
