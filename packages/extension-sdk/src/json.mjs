import { fail } from './error.mjs';
import { types } from 'node:util';
export const READ_BYTES=8*1024*1024-1;
export const WRITE_BYTES=4*1024*1024;
export const MAX_DEPTH=48;
export const MAX_NODES=65536;
const I64_MIN=-9223372036854775808n;
const U64_MAX=18446744073709551615n;
const decoder=new TextDecoder('utf-8',{fatal:true,ignoreBOM:true});

// JSON.parse overwrites duplicate keys. Validate the bounded standard grammar
// first; use the built-in parser for values, never eval or an old value adapter.
function validate(text) {
  let position=0,nodes=0;
  const number=/-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?/y;
  function space(){while(position<text.length && ' \t\r\n'.includes(text[position]))position++;}
  function string(){
    const start=position;
    if(text[position++]!=='"')fail();
    while(position<text.length){
      const code=text.charCodeAt(position++);
      if(code===34){
        let value;try{value=JSON.parse(text.slice(start,position));}catch{fail();}
        if(!value.isWellFormed())fail();
        return value;
      }
      if(code<32)fail();
      if(code===92){
        const escaped=text[position++];
        if(escaped==='u'){
          const hex=text.slice(position,position+4);
          if(!/^[0-9a-fA-F]{4}$/.test(hex))fail();
          position+=4;
        }else if(escaped===undefined || !'"\\/bfnrt'.includes(escaped))fail();
      }
    }
    fail();
  }
  function value(depth){
    if(depth>MAX_DEPTH || ++nodes>MAX_NODES)fail('ObservationLimit');
    space();const first=text[position];
    if(first==='"'){string();return;}
    if(first==='{'){
      position++;space();const keys=new Set();
      if(text[position]==='}'){position++;return;}
      for(;;){
        space();const key=string();if(keys.has(key))fail();keys.add(key);
        space();if(text[position++]!==':')fail();value(depth+1);space();
        const end=text[position++];if(end==='}')return;if(end!==',')fail();
      }
    }
    if(first==='['){
      position++;space();if(text[position]===']'){position++;return;}
      for(;;){value(depth+1);space();const end=text[position++];if(end===']')return;if(end!==',')fail();}
    }
    for(const literal of ['true','false','null'])if(text.startsWith(literal,position)){position+=literal.length;return;}
    number.lastIndex=position;const match=number.exec(text);
    if(!match || !Number.isFinite(Number(match[0])))fail();
    position=number.lastIndex;
  }
  value(1);space();if(position!==text.length)fail();
}
export function parseJSON(bytes){
  if(!(bytes instanceof Uint8Array))fail('InvalidInput');
  if(bytes.byteLength>READ_BYTES)fail('ObservationLimit');
  let text;try{text=decoder.decode(bytes);}catch{fail();}
  validate(text);
  try{
    return JSON.parse(text,(_key,value,context)=>{
      if(typeof value==='number' && !Number.isSafeInteger(value) && /^-?\d+$/.test(context.source) && context.source.length<=20){
        const exact=BigInt(context.source);if(exact>=I64_MIN && exact<=U64_MAX)return exact;
      }
      return value;
    });
  }catch{fail();}
}

export function encodeJSON(value,maximum=WRITE_BYTES){
  if(!Number.isSafeInteger(maximum)||maximum<1||maximum>WRITE_BYTES)fail('InvalidInput');
  let bytes=0,nodes=0;const parts=[],active=new Set();
  function push(text){
    const length=Buffer.byteLength(text);if(length>maximum-bytes)fail('ObservationLimit');
    bytes+=length;parts.push(Buffer.from(text));
  }
  function quoted(text){
    if(text.length>maximum-bytes)fail('ObservationLimit');
    if(!text.isWellFormed())fail('InvalidInput');
    let chunk='"';
    for(const character of text){
      const code=character.charCodeAt(0);
      chunk+=character==='"'?'\\"':character==='\\'?'\\\\':code<32?'\\u'+code.toString(16).padStart(4,'0'):character;
      if(chunk.length>=8192){push(chunk);chunk='';}
    }
    push(chunk+'"');
  }
  function visit(item,depth){
    if(depth>MAX_DEPTH || ++nodes>MAX_NODES)fail('ObservationLimit');
    if(item===null){push('null');return;}
    switch(typeof item){
      case 'boolean':push(item?'true':'false');return;
      case 'number':if(!Number.isFinite(item))fail('InvalidInput');push(Object.is(item,-0)?'-0.0':JSON.stringify(item));return;
      case 'bigint':if(item<I64_MIN || item>U64_MAX)fail('InvalidInput');push(item.toString());return;
      case 'string':quoted(item);return;
      case 'object':break;
      default:fail('InvalidInput');
    }
    if(types.isProxy(item) || active.has(item) || JSON.isRawJSON(item))fail('InvalidInput');
    const array=Array.isArray(item),prototype=Object.getPrototypeOf(item);
    if(array?prototype!==Array.prototype:prototype!==Object.prototype && prototype!==null)fail('InvalidInput');
    if(array && item.length>MAX_NODES-nodes)fail('ObservationLimit');
    const keys=Reflect.ownKeys(item);
    if(keys.length>MAX_NODES-nodes+(array?1:0))fail('ObservationLimit');
    active.add(item);
    if(array){
      if(keys.length!==item.length+1)fail('InvalidInput');
      push('[');
      for(let i=0;i<item.length;i++){
        const descriptor=Object.getOwnPropertyDescriptor(item,String(i));
        if(!descriptor || !Object.hasOwn(descriptor,'value') || !descriptor.enumerable)fail('InvalidInput');
        if(i)push(',');visit(descriptor.value,depth+1);
      }
      push(']');
    }else{
      push('{');let count=0;
      for(const key of keys){
        if(typeof key!=='string')fail('InvalidInput');
        const descriptor=Object.getOwnPropertyDescriptor(item,key);
        if(!descriptor || !Object.hasOwn(descriptor,'value') || !descriptor.enumerable)fail('InvalidInput');
        if(count++)push(',');quoted(key);push(':');visit(descriptor.value,depth+1);
      }
      push('}');
    }
    active.delete(item);
  }
  visit(value,1);return Buffer.concat(parts,bytes);
}
