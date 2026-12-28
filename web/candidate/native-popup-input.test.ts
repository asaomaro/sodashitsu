import { afterEach, expect, it, vi } from 'vitest';
import type { DirectTerminal as Terminal } from '../src/direct-terminal';
import type { Snapshot } from '../src/protocol';
import { header } from '../tests/fixtures';
import { installPopupInput } from './native-popup-input';

afterEach(() => vi.unstubAllGlobals());
it('sends Kitty press, repeat and release only while the painted popup owns input', () => {
  const element = new EventTarget(), textarea = {};
  vi.stubGlobal('navigator', {}); vi.stubGlobal('document', {activeElement:textarea});
  let handler!: (event: KeyboardEvent) => boolean, data!: (value:string) => void;
  const term = { element, textarea, attachCustomKeyEventHandler: (fn: typeof handler) => {handler=fn;},
    onData: (fn: typeof data) => {data=fn;return {dispose(){}};}, onBinary: () => ({dispose(){}}) } as unknown as Terminal;
  const h = header(); h.input.report_all_keys_as_escape=true; h.input.report_event_types=true; h.input.report_associated_text=true;
  const snapshot = {header:h} as Snapshot;
  const sent = vi.fn(); let current=true;
  const stop = installPopupInput(term,()=>snapshot,()=>current,sent);
  const key = (type:string,repeat=false) => ({type,key:'a',code:'KeyA',location:0,ctrlKey:false,altKey:false,shiftKey:false,metaKey:false,repeat,isComposing:false,keyCode:65,getModifierState:()=>false,preventDefault(){},stopPropagation(){}} as unknown as KeyboardEvent);
  expect(handler(key('keydown'))).toBe(false);
  expect(handler(key('keydown',true))).toBe(false);
  expect(handler(key('keyup'))).toBe(false);
  expect(sent.mock.calls.map(([value]) => new TextDecoder().decode(value))).toEqual(['\x1b[97;1:1;97u','\x1b[97;1:2;97u','\x1b[97;1:3u']);
  data('あ'); expect(new TextDecoder().decode(sent.mock.calls.at(-1)?.[0])).toBe('\x1b[0;1;12354u');
  current=false; data('b'); expect(sent).toHaveBeenCalledTimes(4);
  stop();
});

it('uses the last accepted modes during a later paint and rejects input after ownership is lost', () => {
  const element = new EventTarget(), textarea = {};
  vi.stubGlobal('navigator', {}); vi.stubGlobal('document', {activeElement:textarea});
  let handler!: (event: KeyboardEvent) => boolean;
  const term = { element,textarea,attachCustomKeyEventHandler:(fn:typeof handler)=>{handler=fn;},
    onData:()=>({dispose(){}}),onBinary:()=>({dispose(){}}) } as unknown as Terminal;
  const old = header(); old.input.report_all_keys_as_escape=true; old.input.report_event_types=true;
  const accepted = {header:old} as Snapshot;
  let current=true, painting=true;
  const sent=vi.fn(), stop=installPopupInput(term,()=>current ? accepted : null,()=>current,sent);
  const key=(type:string)=>({type,key:'a',code:'KeyA',location:0,ctrlKey:false,altKey:false,shiftKey:false,metaKey:false,repeat:false,isComposing:false,keyCode:65,getModifierState:()=>false,preventDefault(){},stopPropagation(){}} as unknown as KeyboardEvent);
  handler(key('keydown'));
  // A new frame remains in flight; only the previously accepted snapshot is exposed.
  expect(painting).toBe(true); handler(key('keyup'));
  expect(new TextDecoder().decode(sent.mock.calls[1]?.[0])).toBe('\x1b[97;1:3u');
  current=false; painting=false; handler(key('keydown'));
  expect(sent).toHaveBeenCalledTimes(2);
  stop();
});
