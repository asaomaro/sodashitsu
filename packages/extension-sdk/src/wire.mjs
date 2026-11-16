import { validateAppCall } from './app.mjs';
import { randomUUID } from 'node:crypto';
import { inspect,types } from 'node:util';
import { fail } from './error.mjs';
import { READ_BYTES,WRITE_BYTES,encodeJSON,parseJSON } from './json.mjs';
export { READ_BYTES,WRITE_BYTES } from './json.mjs';
export const CHUNK_BYTES=8192;
const identifier=value=>typeof value==='string' && /^[A-Za-z0-9_.:-]{1,64}$/.test(value);
export const uuid=value=>typeof value==='string' && /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/.test(value) && value!=='00000000-0000-0000-0000-000000000000';
export const object=value=>value!==null && typeof value==='object' && !Array.isArray(value);
function keys(value,required,optional=[]){
  if(!object(value)||required.some(key=>!Object.hasOwn(value,key))||Object.keys(value).some(key=>!required.includes(key)&&!optional.includes(key)))fail();
}
function names(value,max){if(!Array.isArray(value)||value.length>max||value.some(name=>!identifier(name)))fail();}
function positive(value){return (typeof value==='number'&&Number.isSafeInteger(value)&&value>0)||(typeof value==='bigint'&&value>0n&&value<=18446744073709551615n);}
function freeze(value){if(object(value)||Array.isArray(value)){for(const child of Object.values(value))freeze(child);Object.freeze(value);}return value;}
function displayEvent(type,value){
  if(type==='display.closed'){
    keys(value,['type','paneId','displayId','version','name','reason','at']);
    if(!['closed','dismissed','ttl','pane_closed','out_of_scope','run_stopped','script_disabled','render_failed','navigated','unresponsive','focus_steal'].includes(value.reason))fail();
  }else{
    keys(value,['type','paneId','displayId','version','operationId','name','action','at'],['data']);
    if(!uuid(value.operationId)||!identifier(value.action))fail();
    if(Object.hasOwn(value,'data')){
      if(!object(value.data)||Object.keys(value.data).length>64||Object.entries(value.data).some(([key,value])=>!key.length||Buffer.byteLength(key)>256||[...key].length>64||typeof value!=='string'||value.length>8192)||encodeJSON(value.data).byteLength>8192)fail();
    }
  }
  if(!['paneId','displayId','version'].every(key=>uuid(value[key]))||typeof value.name!=='string'||!/^[A-Za-z0-9_-]{1,32}$/.test(value.name)||typeof value.at!=='string'||!value.at.length||Buffer.byteLength(value.at)>40||/[\u0000-\u001f\u007f-\u009f]/.test(value.at))fail();
}
export function decodeHostLine(bytes){
  const value=parseJSON(bytes);if(!object(value)||typeof value.type!=='string')fail();
  const type=value.type;
  if(type==='ext.hello'){
    keys(value,['type','v','runId','extension','allow','onUnresponsive','methods','events','display','limits']);
    if(value.v!==1||!uuid(value.runId))fail();
    const extension=value.extension;
    if(!object(extension)||!['user','project'].includes(extension.scope))fail();
    keys(extension,extension.scope==='user'?['id','scope']:['id','scope','root']);
    if(typeof extension.id!=='string'||!/^[a-z0-9][a-z0-9_-]{0,63}$/.test(extension.id))fail();
    if(extension.scope==='project'&&(typeof extension.root!=='string'||!extension.root.length))fail();
    if(!Array.isArray(value.allow)||value.allow.length>3||value.allow.some(name=>!['script-html','agent-start','desktop-agent'].includes(name))||new Set(value.allow).size!==value.allow.length)fail();
    if(!['pass','block'].includes(value.onUnresponsive))fail();
    names(value.methods,64);names(value.events,8);
    if(!value.methods.includes('ext.features')||!value.methods.includes('ext.panes'))fail();
    keys(value.display,['features','scriptEnabled','limits']);
    if(!Array.isArray(value.display.features)||typeof value.display.scriptEnabled!=='boolean'||!object(value.display.limits))fail();
    keys(value.limits,['lineBytes','requestsPerSec','inputBytesPerSec','outQueueLines','displays','displayBytes']);
    if(Object.values(value.limits).some(limit=>!positive(limit)))fail();
    return {kind:'hello',value:freeze(value)};
  }
  if(type==='ext.result'){
    if(typeof value.ok!=='boolean'||!uuid(value.id))fail();
    keys(value,value.ok?['type','id','ok']:['type','id','ok','error'],value.ok?['result']:[]);
    if(!value.ok){keys(value.error,['code','message']);if(typeof value.error.code!=='string'||typeof value.error.message!=='string')fail();}
    return {kind:'reply',id:value.id,ok:value.ok,result:value.result,error:value.error};
  }
  if(type==='ext.panes'){keys(value,['type','panes']);if(!Array.isArray(value.panes))fail();}
  else if(type==='ext.error'){keys(value,['type','code','message']);if(typeof value.code!=='string'||typeof value.message!=='string')fail();}
  else if(type==='ext.dropped'){keys(value,['type','count']);if(!positive(value.count))fail();}
  else if(type==='app.call')validateAppCall(value,bytes);
  else if(type==='display.action'||type==='display.closed')displayEvent(type,value);else if(!identifier(type))fail();
  return {kind:'event',type,value};
}
export function requestLine(method,params){
  if(typeof method!=='string'||!method.length||method.length>256||Buffer.byteLength(method)>256||[...method].length>64||(params!==undefined&&(types.isProxy(params)||!object(params))))fail('InvalidInput');
  const id=randomUUID(),value={id,method};if(params!==undefined)value.params=params;
  const bytes=encodeJSON(value);return {id,bytes:Buffer.concat([bytes,Buffer.from('\n')])};
}
export class Framer {
  #parts=[];#held=0;#last=undefined;#failed=false;
  get heldBytes(){return this.#held;}
  #clear(){this.#parts=[];this.#held=0;this.#last=undefined;}
  feed(chunk){
    if(this.#failed)fail();
    try{
      if(!(chunk instanceof Uint8Array)||chunk.byteLength>CHUNK_BYTES)fail('ObservationLimit');
      const lines=[];
      let start=0;
      while(start<chunk.byteLength){
        let end=start;while(end<chunk.byteLength&&chunk[end]!==10)end++;
        const piece=chunk.subarray(start,end),last=piece.length?piece[piece.length-1]:this.#last;
        if(this.#held+piece.length>READ_BYTES+(last===13?1:0))fail('ObservationLimit');
        if(piece.length){this.#parts.push(Buffer.from(piece));this.#held+=piece.length;this.#last=last;}
        if(end<chunk.byteLength){
          let line=Buffer.concat(this.#parts,this.#held);this.#clear();
          if(line.at(-1)===13)line=line.subarray(0,-1);
          if(!line.every(byte=>byte===32||byte===9||byte===13))lines.push(line);
        }
        start=end+1;
      }
      return lines;
    }catch(error){this.#failed=true;this.#clear();throw error;}
  }
  finish(){if(this.#failed)fail();if(this.#held){this.#failed=true;this.#clear();fail('Truncated');}}
  [inspect.custom](){return `Framer(heldBytes=${this.#held},failed=${this.#failed})`;}
}
