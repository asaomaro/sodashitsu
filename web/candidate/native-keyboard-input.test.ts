import { afterEach, describe, expect, it, vi } from 'vitest';
import type { DirectTerminal as Terminal } from '../src/direct-terminal';
import type { TerminalRegistry } from '../adopted/packages/web/src/term/TerminalRegistry';
import type { KeyboardEventLike } from '@sodashitsu/client-core';
import type { Client } from '../src/client';
import type { Snapshot } from '../src/protocol';
import { header, P } from '../tests/fixtures';
import { NativeKeyboardInput } from './native-keyboard-input';

afterEach(()=>vi.unstubAllGlobals());
function fixture(){
  const textarea={},term={textarea,cols:200,rows:30,element:{querySelector:()=>({getBoundingClientRect:()=>({left:0,top:0,width:2000,height:600})})}} as unknown as Terminal;
  vi.stubGlobal('navigator',{});vi.stubGlobal('document',{activeElement:textarea,addEventListener:()=>{}});
  const registry={get:()=>({term}),isVisible:()=>true} as unknown as TerminalRegistry;
  const h=header();h.input.report_all_keys_as_escape=true;h.input.report_event_types=true;h.input.report_associated_text=true;
  const snapshot={header:h,rows:new Map(),exit:null,error:null,reset:false} as Snapshot;
  const input=vi.fn(),client={appGeneration:1,connectionId:'connection',activePaneId:P,canResize:()=>true,input,report:vi.fn()} as unknown as Client;
  let allowed=true;const keyboard=new NativeKeyboardInput(client,()=>registry,()=>snapshot,()=>allowed);
  const event=(type:string,repeat=false)=>({type,key:'a',code:'KeyA',location:0,ctrlKey:false,altKey:false,shiftKey:false,metaKey:false,repeat,isComposing:false,keyCode:65,getModifierState:()=>false,preventDefault(){}} as KeyboardEventLike);
  return {term,snapshot,keyboard,input,event,deny:()=>{allowed=false;}};
}
describe('native terminal keyboard and mouse',()=>{
  it('sends Kitty press/repeat/release only for an accepted physical press',()=>{
    const f=fixture();expect(f.keyboard.key(f.event('keydown'),f.term,P)).toBe(false);
    expect(f.keyboard.key(f.event('keydown',true),f.term,P)).toBe(false);expect(f.keyboard.key(f.event('keyup'),f.term,P)).toBe(false);
    expect(f.input.mock.calls.map(call=>new TextDecoder().decode(call[1]))).toEqual(['\x1b[97;1:1;97u','\x1b[97;1:2;97u','\x1b[97;1:3u']);
    f.keyboard.key(f.event('keyup'),f.term,P);expect(f.input).toHaveBeenCalledTimes(3);
  });
  it('does not encode paste as IME and guards stale associated text',()=>{
    const f=fixture();expect(f.keyboard.text(P,'かな',true)).toBe(false);expect(f.keyboard.text(P,'かな',false)).toBe(true);
    expect(new TextDecoder().decode(f.input.mock.calls[0]![1])).toBe('\x1b[0;1;12363:12394u');
    const guard=f.input.mock.calls[0]![2] as ()=>boolean;f.deny();expect(guard()).toBe(false);
  });
  it('uses UTF-8 mouse coordinates without also using SGR',()=>{
    const f=fixture(),mode=f.snapshot.header.input;mode.mouse_utf8=true;mode.mouse_click=true;mode.mouse_sgr=false;
    const event={type:'mousedown',button:0,buttons:1,clientX:1500,clientY:100,shiftKey:false,altKey:false,ctrlKey:false,defaultPrevented:false,preventDefault:vi.fn(),stopImmediatePropagation:vi.fn()} as unknown as MouseEvent;
    f.keyboard.mouse(P,f.term,{ownsMouseEvent:()=>false},event);
    expect(f.input).toHaveBeenCalledOnce();expect([...f.input.mock.calls[0]![1]]).toEqual([...new TextEncoder().encode('\x1b[M '+String.fromCodePoint(183,38))]);
    mode.mouse_sgr=true;f.keyboard.mouse(P,f.term,{ownsMouseEvent:()=>false},event);expect(f.input).toHaveBeenCalledOnce();
  });
});
