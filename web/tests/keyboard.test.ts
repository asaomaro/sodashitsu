import { expect,it } from 'vitest';
import { kittyKey,pasteInput,textInput,utf8Mouse } from '../src/keyboard';
import { header } from './fixtures';
const key=(overrides:Record<string,unknown>={})=>({key:'a',code:'KeyA',type:'keydown',location:0,shiftKey:false,ctrlKey:false,altKey:false,metaKey:false,repeat:false,isComposing:false,getModifierState:()=>false,...overrides});
it('delegates ordinary text and functional keys, without synthesizing releases',()=>{
 const modes=header().input;expect(kittyKey(key(),modes)).toBeNull();expect(kittyKey(key({key:'ArrowUp'}),modes)).toBeNull();expect(kittyKey(key({type:'keyup'}),modes)).toBe('');
});
it('disambiguates control and Escape but preserves the Enter/Tab/Backspace recovery keys',()=>{
 const modes={...header().input,disambiguate_escape_codes:true};expect(kittyKey(key({ctrlKey:true}),modes)).toBe('\x1b[97;5u');expect(kittyKey(key({key:'Escape'}),modes)).toBe('\x1b[27;1u');
 for(const name of ['Enter','Tab','Backspace'])expect(kittyKey(key({key:name}),modes)).toBeNull();
});
it('reports event types and all keys including modifiers and alternate layout keys',()=>{
 const modes={...header().input,report_all_keys_as_escape:true,report_event_types:true,report_associated_text:true,report_alternate_keys:true};
 expect(kittyKey(key({key:'A',shiftKey:true,repeat:true}),modes)).toBe('\x1b[97:65;2:2;65u');
 expect(kittyKey(key({key:'a',type:'keyup'}),modes)).toBe('\x1b[97;1:3u');
 expect(kittyKey(key({key:'Control',code:'ControlRight',location:2,ctrlKey:true}),modes)).toBe('\x1b[57448;5:1u');
 expect(kittyKey(key({key:'с'}),modes)).toBe('\x1b[1089::97;1:1;1089u');
 expect(kittyKey(key({key:'ArrowUp',code:'ArrowUp'}),modes)).toBe('\x1b[1;1:1A');
});
it('uses available current layout for shifted punctuation and keypad identity',()=>{
 const modes={...header().input,report_all_keys_as_escape:true,report_alternate_keys:true};
 expect(kittyKey(key({key:'+',code:'Equal',shiftKey:true}),modes,new Map([['Equal','=']]))).toBe('\x1b[61:43;2u');
 expect(kittyKey(key({key:'Enter',code:'NumpadEnter',location:3}),modes)).toBe('\x1b[57414;1u');
});
it('does not encode incomplete composition and emits committed IME text once as text-only input',()=>{
 const modes={...header().input,report_all_keys_as_escape:true,report_associated_text:true};
 expect(kittyKey(key({key:'Process',isComposing:true}),modes)).toBeNull();expect(textInput('操舵',modes)).toBe('\x1b[0;1;25805:33333u');
 expect(textInput('操舵',header().input)).toBe('操舵');
});
it('preserves raw paste text and encodes UTF8 mouse coordinates beyond legacy byte range',()=>{
 expect(pasteInput('a\nb', {...header().input,bracketed_paste:true})).toBe('\x1b[200~a\rb\x1b[201~');
 const bytes=utf8Mouse(0,500,300);expect(new TextDecoder().decode(bytes)).toBe('\x1b[M '+String.fromCodePoint(532,332));
});

it('uses canonical functional escape codes under disambiguation even in application cursor mode',()=>{
 const modes={...header().input,disambiguate_escape_codes:true,application_cursor:true};
 expect(kittyKey(key({key:'ArrowUp',code:'ArrowUp'}),modes)).toBe('\x1b[1;1A');
 expect(kittyKey(key({key:'F13',code:'F13'}),modes)).toBe('\x1b[57376;1u');
});
