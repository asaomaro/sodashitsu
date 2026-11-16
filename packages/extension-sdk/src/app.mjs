// Current bounded AppCall value DTO. Parsing never grants host permissions.
import { types } from 'node:util';
import { encodeJSON,parseJSON } from './json.mjs';
import { fail } from './error.mjs';
const object=value=>value!==null&&typeof value==='object'&&!Array.isArray(value);
const uuid=value=>typeof value==='string'&&/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/.test(value)&&value!=='00000000-0000-0000-0000-000000000000';
function fields(value,keys){
 if(!object(value)||Object.keys(value).length!==keys.length||keys.some(key=>!Object.hasOwn(value,key)))fail();
}
const checked=new WeakSet();
// The current host already serialized its bounded values. Inspect original
// field spans instead of changing escape/float spelling and counting that.
function spans(bytes){
 let i=0;const result=new Map();
 const space=()=>{while([9,10,13,32].includes(bytes[i]))i++;};
 const string=()=>{i++;while(i<bytes.length){if(bytes[i]===92){i+=2;}else if(bytes[i++]===34)return;}fail();};
 function end(){
  if(bytes[i]===34){string();return;}
  if(bytes[i]===123||bytes[i]===91){
   let depth=0;
   do {const byte=bytes[i];if(byte===34){string();continue;}if(byte===123||byte===91)depth++;else if(byte===125||byte===93)depth--;i++;}while(depth>0&&i<bytes.length);
  }else while(i<bytes.length&&![9,10,13,32,44,125,93].includes(bytes[i]))i++;
 }
 space();if(bytes[i++]!==123)fail();space();
 while(bytes[i]!==125){
  const start=i;string();const key=JSON.parse(Buffer.from(bytes.subarray(start,i)).toString('utf8'));
  space();if(bytes[i++]!==58)fail();space();const value=i;end();result.set(key,i-value);
  space();if(bytes[i]===125)break;if(bytes[i++]!==44)fail();space();
 }
 return result;
}
function bounded(value,depth,nodes){
 let count=0;
 function visit(value,level){
  if(level>depth||++count>nodes)fail('ObservationLimit');
  if(object(value)||Array.isArray(value))for(const child of Object.values(value))visit(child,level+1);
 }
 visit(value,1);
}
// Only called with parsed plain JSON, including from the accessor below.
export function validateAppCall(value,bytes){
 if(!(bytes instanceof Uint8Array)||bytes.byteLength>70*1024)fail('ObservationLimit');
 const sizes=spans(bytes);
 if(sizes.get('params')>64*1024||sizes.get('target')>5120)fail('ObservationLimit');
 bounded(value,9,4128);
 fields(value,['type','call_id','operation','params','target']);
 if(value.type!=='app.call'||!uuid(value.call_id)||typeof value.operation!=='string'||!/^[A-Za-z0-9_.:-]{1,64}$/.test(value.operation)||!object(value.params))fail();
 bounded(value.params,8,4096);
 const target=value.target;
 fields(target,['workspace_id','tab_id','pane_id','instance_id','run_id','registration_version','extension_key']);
 bounded(target,2,16);
 if(!['workspace_id','tab_id','pane_id','instance_id','run_id','registration_version'].every(key=>uuid(target[key])))fail();
 if(typeof target.extension_key!=='string'||!target.extension_key.length||/[\u0000-\u001f\u007f-\u009f]/.test(target.extension_key))fail();
 if(Buffer.byteLength(target.extension_key)>2048)fail('ObservationLimit');
 checked.add(value);
 return freeze(value);
}
function freeze(value){
 if(object(value)||Array.isArray(value)){for(const child of Object.values(value))freeze(child);Object.freeze(value);}
 return value;
}
export function appCall(event){
 if(!object(event)||types.isProxy(event))fail('InvalidInput');
 const type=Object.getOwnPropertyDescriptor(event,'type');
 if(!type||!Object.hasOwn(type,'value'))fail('InvalidInput');
 if(type.value!=='app.call')return undefined;
 const value=Object.getOwnPropertyDescriptor(event,'value');
 if(!value||!Object.hasOwn(value,'value'))fail('InvalidInput');
 // Copy through the exact bounded codec before traversing caller-owned objects.
 if(checked.has(value.value))return value.value;
 const bytes=encodeJSON(value.value,70*1024);
 return validateAppCall(parseJSON(bytes),bytes);
}
