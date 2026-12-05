import { afterEach, describe, expect, it, vi } from 'vitest';
import type { InputGate } from '@sodashitsu/client-core';
import type { TerminalRegistry } from '../adopted/packages/web/src/term/TerminalRegistry';
import type { Client } from '../src/client';
import type { ClipboardImageInput } from '../src/clipboard-image';
import type { DroppedFileInput } from '../src/dropped-file';
import type { Snapshot } from '../src/protocol';
import { header, P, R } from '../tests/fixtures';
import { NativeFileInput, NativeImageInput } from './native-file-input';

afterEach(()=>vi.unstubAllGlobals());
function fixture() {
  const textarea=new EventTarget(), document=Object.assign(new EventTarget(),{activeElement:textarea});vi.stubGlobal('document',document);
  const entry={term:{textarea,paste:vi.fn()}}, registry={get:()=>entry,isVisible:()=>true,focus:()=>{document.activeElement=textarea;}} as unknown as TerminalRegistry;
  const snapshot={header:header(),rows:new Map(),exit:null,error:null,reset:true} as Snapshot;
  const requests:ClipboardImageInput[]=[],drops:DroppedFileInput[]=[];
  const input=vi.fn(),client={appGeneration:1,connectionId:'c',activePaneId:P,statuses:new Map([[P,{status:'running',run_id:R}]]),canResize:()=>true,input,
    inputClipboardImage:(_pane:string,request:ClipboardImageInput)=>requests.push(request),
    inputDroppedFile:(_pane:string,request:DroppedFileInput)=>drops.push(request),report:vi.fn()} as unknown as Client;
  const gate={blocksTransfer:()=>false} as unknown as InputGate;
  return {textarea,document,entry,registry,snapshot,client,gate,requests,drops,input};
}
describe('native source input facade',()=>{
  it('reserves the existing transfer before image clipboard read completes and cancels on focus loss',async()=>{
    const f=fixture(); let finish!:(value:unknown[])=>void;
    vi.stubGlobal('navigator',{clipboard:{read:()=>new Promise<unknown[]>(resolve=>{finish=resolve;})}});
    const image=new NativeImageInput(f.client,()=>f.registry,f.gate,()=>f.snapshot,()=>true);
    image.pasteClipboard(P);
    expect(f.requests).toHaveLength(1);
    const read=f.requests[0]!.read(new AbortController().signal);
    f.textarea.dispatchEvent(new Event('blur'));
    expect(f.requests[0]!.scope?.aborted).toBe(true);
    finish([{types:['image/png'],getType:async()=>new Blob(['image'],{type:'image/png'})}]);
    // The FIFO owns cancellation via the request scope, including a late read.
    await read;
  });
  it('submits image into the native FIFO and aborts old ownership',()=>{
    const f=fixture(),image=new NativeImageInput(f.client,()=>f.registry,f.gate,()=>f.snapshot,()=>true);
    image.pasteBlob(P,new Blob(['image'],{type:'image/png'}));expect(f.requests).toHaveLength(1);
    expect(f.requests[0]!.modes()).toBe(f.snapshot.header.input);
    image.resetForMachineSwitch();expect(f.requests[0]!.scope?.aborted).toBe(true);
    image.pasteBlob(P,new Blob(['next'],{type:'image/png'}));expect(f.requests).toHaveLength(2);
    f.requests[0]!.onFinished?.();image.resetForMachineSwitch();expect(f.requests[1]!.scope?.aborted).toBe(true);
  });
  it('refuses an image while a structural input hold owns the target',()=>{
    const f=fixture(),gate={blocksTransfer:()=>true} as unknown as InputGate;
    const image=new NativeImageInput(f.client,()=>f.registry,gate,()=>f.snapshot,()=>true);
    image.pasteBlob(P,new Blob(['image'],{type:'image/png'}));expect(f.requests).toHaveLength(0);
  });
  it('queues a release only when the image key falls back or an ordinary repeat was sent',()=>{
    const f=fixture();f.snapshot.header.input.report_all_keys_as_escape=true;f.snapshot.header.input.report_event_types=true;
    const image=new NativeImageInput(f.client,()=>f.registry,f.gate,()=>f.snapshot,()=>true);
    const make=(type:string,ctrl:boolean,repeat=false)=>{const event=new Event(type);Object.defineProperties(event,{key:{value:'k'},code:{value:'KeyK'},location:{value:0},ctrlKey:{value:ctrl},altKey:{value:false},shiftKey:{value:false},metaKey:{value:false},repeat:{value:repeat},isComposing:{value:false},getModifierState:{value:()=>false}});return event as unknown as KeyboardEvent;};
    image.fromKey(P,'\x0b',make('keydown',true));const release=make('keyup',false);f.document.dispatchEvent(release);
    expect(image.keyEvent(P,release,f.entry.term as never)).toBe(true);expect(f.input).toHaveBeenCalledOnce();
    const guard=f.input.mock.calls[0]![2] as ()=>boolean;expect(guard()).toBe(false);f.requests[0]!.onFallback?.();expect(guard()).toBe(true);
    image.resetForMachineSwitch();expect(guard()).toBe(false);
  });
  it('encodes an image fallback with the pending modifier selected by the source router',()=>{
    const f=fixture();f.snapshot.header.input.report_all_keys_as_escape=true;f.snapshot.header.input.report_event_types=true;
    const image=new NativeImageInput(f.client,()=>f.registry,f.gate,()=>f.snapshot,()=>true);
    const event={type:'keydown',key:'v',code:'KeyV',location:0,ctrlKey:false,altKey:false,shiftKey:false,metaKey:false,repeat:false,isComposing:false,getModifierState:()=>false} as unknown as KeyboardEvent;
    const applied={key:'v',code:'KeyV',type:'keydown',ctrl:true,alt:false,shift:false,meta:false,composing:false};
    const fromKey=image.fromKey.bind(image) as unknown as (pane:string,fallback:string,event:KeyboardEvent,resolved:typeof applied)=>void;
    fromKey(P,'\x16',event,applied);
    expect(f.requests[0]!.fallback).toBe('\x1b[118;5:1u');
  });
  it('sends an ordinary repeat after a one-shot modifier has been consumed',()=>{
    const f=fixture();f.snapshot.header.input.report_all_keys_as_escape=true;f.snapshot.header.input.report_event_types=true;
    const image=new NativeImageInput(f.client,()=>f.registry,f.gate,()=>f.snapshot,()=>true);
    const make=(type:string,repeat=false)=>{const event=new Event(type);Object.defineProperties(event,{key:{value:'v'},code:{value:'KeyV'},location:{value:0},ctrlKey:{value:false},altKey:{value:false},shiftKey:{value:false},metaKey:{value:false},repeat:{value:repeat},isComposing:{value:false},getModifierState:{value:()=>false}});return event as unknown as KeyboardEvent;};
    const applied={key:'v',code:'KeyV',type:'keydown' as const,ctrl:true,alt:false,shift:false,meta:false,composing:false};
    image.fromKey(P,'\x16',make('keydown'),applied);
    expect(image.keyEvent(P,make('keydown',true),f.entry.term as never)).toBe(true);
    expect(new TextDecoder().decode(f.input.mock.calls[0]![1])).toBe('\x1b[118;1:2u');
    const release=make('keyup');f.document.dispatchEvent(release);expect(image.keyEvent(P,release,f.entry.term as never)).toBe(true);
    expect((f.input.mock.calls[1]![2] as ()=>boolean)()).toBe(true);
  });
  it('waits for the explicit target to become active before admitting a dropped file',()=>{
    const f=fixture();(f.client as unknown as {activePaneId:string|null}).activePaneId=null;
    const refresh=vi.fn(),toast=vi.fn();const files=new NativeFileInput(f.client,()=>f.registry,f.gate,()=>f.snapshot,()=>true,()=> 'auto',refresh,toast);
    const file=new File(['hello'],'hello.txt',{type:'text/plain'});
    const transfer={types:['Files'],items:[{kind:'file',webkitGetAsEntry:()=>({isFile:true,isDirectory:false}),getAsFile:()=>file}],files:[file],getData:()=>''} as unknown as DataTransfer;
    files.dropTransfer(P,transfer);expect(refresh).toHaveBeenCalledOnce();expect(f.drops).toHaveLength(0);
    (f.client as unknown as {activePaneId:string|null}).activePaneId=P;files.viewSettled();
    expect(f.drops).toHaveLength(1);expect(f.drops[0]!.run).toBe(R);expect(f.drops[0]!.files).toEqual([file]);
    f.drops[0]!.onFinished?.();
  });
  it('does not admit a pending drop after the view becomes unavailable',()=>{
    const f=fixture();(f.client as unknown as {activePaneId:string|null}).activePaneId=null;
    let allowed=true;const files=new NativeFileInput(f.client,()=>f.registry,f.gate,()=>f.snapshot,()=>allowed,()=> 'auto',()=>{},vi.fn());
    const file=new File(['hello'],'hello.txt',{type:'text/plain'});
    const transfer={types:['Files'],items:[{kind:'file',webkitGetAsEntry:()=>({isFile:true,isDirectory:false}),getAsFile:()=>file}],files:[file],getData:()=>''} as unknown as DataTransfer;
    files.dropTransfer(P,transfer);allowed=false;(f.client as unknown as {activePaneId:string|null}).activePaneId=P;files.viewSettled();
    expect(f.drops).toHaveLength(0);
  });
  it('discards a file link resolution when its native owner changes',async()=>{
    const f=fixture();let live=true,finish!:(value:unknown[])=>void;
    const port={current:()=>live,resolve:()=>new Promise<unknown[]>(resolve=>{finish=resolve;})};
    (f.client as unknown as {terminalFiles:()=>unknown}).terminalFiles=()=>port;
    const files=new NativeFileInput(f.client,()=>f.registry,f.gate,()=>f.snapshot,()=>true,()=> 'auto',()=>{},vi.fn());
    const pending=files.resolve(P,['/tmp/example']);live=false;
    finish([{kind:'file',path:'/tmp/example',revision:'a'.repeat(64),size:1}]);
    expect(await pending).toEqual([null]);
  });
});
