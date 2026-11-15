import type { InputModes } from './protocol';
const CSI='\x1b[';
type Key=Pick<KeyboardEvent,'key'|'code'|'type'|'location'|'shiftKey'|'ctrlKey'|'altKey'|'metaKey'|'repeat'|'isComposing'|'getModifierState'>;
const functional:Record<string,[number,string]>={Escape:[27,'u'],Enter:[13,'u'],Tab:[9,'u'],Backspace:[127,'u'],Insert:[2,'~'],Delete:[3,'~'],ArrowLeft:[1,'D'],ArrowRight:[1,'C'],ArrowUp:[1,'A'],ArrowDown:[1,'B'],PageUp:[5,'~'],PageDown:[6,'~'],Home:[1,'H'],End:[1,'F'],F1:[1,'P'],F2:[1,'Q'],F3:[13,'~'],F4:[1,'S'],F5:[15,'~'],F6:[17,'~'],F7:[18,'~'],F8:[19,'~'],F9:[20,'~'],F10:[21,'~'],F11:[23,'~'],F12:[24,'~'],CapsLock:[57358,'u'],ScrollLock:[57359,'u'],NumLock:[57360,'u'],PrintScreen:[57361,'u'],Pause:[57362,'u'],ContextMenu:[57363,'u']};
const modifiers:Record<string,number>={Shift:57441,Control:57442,Alt:57443,Meta:57444};
const physical:Record<string,string>={Space:' ',Backquote:'`',Minus:'-',Equal:'=',BracketLeft:'[',BracketRight:']',Backslash:'\\',Semicolon:';',Quote:"'",Comma:',',Period:'.',Slash:'/'};
function baseKey(code:string):string|undefined {return /^Key[A-Z]$/.test(code)?code.slice(3).toLowerCase():/^Digit[0-9]$/.test(code)?code.slice(5):physical[code];}
function keypad(key:Key):number|undefined {
  if(key.location!==3)return undefined;
  if(/^Numpad[0-9]$/.test(key.code))return 57399+Number(key.code.slice(-1));
  return ({NumpadDecimal:57409,NumpadDivide:57410,NumpadMultiply:57411,NumpadSubtract:57412,NumpadAdd:57413,NumpadEnter:57414,NumpadEqual:57415,NumpadComma:57416} as Record<string,number>)[key.code];
}
/** null delegates to the widget's ordinary encoder; empty string consumes without sending. */
export function kittyKey(key:Key,modes:InputModes,layout?:ReadonlyMap<string,string>):string|null {
  if(key.isComposing||key.key==='Process'||key.key==='Dead'||key.key==='Unidentified')return null;
  const all=modes.report_all_keys_as_escape;
  const codepoints=[...key.key],textKey=codepoints.length===1;
  const modifier=modifiers[key.key];
  const kp=keypad(key),fn=functional[key.key],extended=/^F(?:1[3-9]|2[0-9]|3[0-5])$/.test(key.key);
  const special=fn!==undefined&&!['CapsLock','ScrollLock','NumLock'].includes(key.key);
  const exception=['Enter','Tab','Backspace'].includes(key.key)&&kp===undefined;
  const encoded=extended||all||!exception&&(
    modes.disambiguate_escape_codes&&(special||textKey&&(key.ctrlKey||key.altKey||key.metaKey)||kp!==undefined)
    ||modes.report_event_types&&special
  );
  if(!encoded||modifier!==undefined&&!all)return key.type==='keyup'?'':null;
  if(key.type==='keyup'&&!modes.report_event_types)return '';
  let number:number,ending='u';
  if(kp!==undefined)number=kp;
  else if(modifier!==undefined)number=modifier+(key.location===2?6:0);
  else if(fn){[number,ending]=fn;}
  else if(/^F(?:[1-9]|[12][0-9]|3[0-5])$/.test(key.key))number=57364+Number(key.key.slice(1))-1;
  else if(textKey)number=(layout?.get(key.code)??key.key.toLowerCase()).codePointAt(0)!;
  else return '';
  let mods=(key.shiftKey?1:0)|(key.altKey?2:0)|(key.ctrlKey?4:0)|(key.metaKey?8:0);
  if(all)mods|=(key.getModifierState('CapsLock')?64:0)|(key.getModifierState('NumLock')?128:0);
  let code=String(number);
  if(textKey&&modes.report_alternate_keys){
    const shifted=key.shiftKey&&key.key.codePointAt(0)!==number?key.key.codePointAt(0):undefined;
    const base=baseKey(key.code)?.codePointAt(0);
    if(shifted!==undefined||base!==undefined&&base!==number)code+=`:${shifted??''}`;
    if(base!==undefined&&base!==number)code+=`:${base}`;
  }
  const event=modes.report_event_types?`:${key.type==='keyup'?3:key.repeat?2:1}`:'';
  const associated=all&&modes.report_associated_text&&textKey&&!key.ctrlKey&&!key.metaKey&&key.type!=='keyup'?`;${key.key.codePointAt(0)}`:'';
  return `${CSI}${code};${mods+1}${event}${associated}${ending}`;
}
export function textInput(text:string,modes:InputModes):string {
  // Text-only OS/IME commits have no physical key identity.
  if(modes.report_all_keys_as_escape&&modes.report_associated_text&&!/[\x00-\x1f\x7f-\x9f]/u.test(text))return `${CSI}0;1;${[...text].map(c=>c.codePointAt(0)).join(':')}u`;
  return text;
}
export function pasteInput(text:string,modes:InputModes):string {
  const normalized=text.replace(/\r?\n/g,'\r');
  return modes.bracketed_paste?`${CSI}200~${normalized}${CSI}201~`:normalized;
}
export function utf8Mouse(button:number,x:number,y:number):Uint8Array {
  return new TextEncoder().encode('\x1b[M'+String.fromCodePoint(button+32,Math.min(2015,x)+32,Math.min(2015,y)+32));
}
