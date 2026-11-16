// Current bounded AppCall value DTO. Parsing never grants host permissions.
import { types } from 'node:util';
import { encodeJSON,parseJSON } from './json.mjs';
import { fail } from './error.mjs';
const object=value=>value!==null&&typeof value==='object'&&!Array.isArray(value);
const uuid=value=>typeof value==='string'&&/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/.test(value)&&value!=='00000000-0000-0000-0000-000000000000';
function fields(value,keys){
 if(!object(value)||Object.keys(value).length!==keys.length||keys.some(key=>!Object.hasOwn(value,key)))fail();
}
function bounded(value,bytes,depth,nodes){
 encodeJSON(value,bytes);
 let count=0;
 function visit(value,level){
  if(level>depth||++count>nodes)fail('ObservationLimit');
  if(object(value)||Array.isArray(value))for(const child of Object.values(value))visit(child,level+1);
 }
 visit(value,1);
}
// Only called with parsed plain JSON, including from the accessor below.
export function validateAppCall(value){
 bounded(value,70*1024,9,4128);
 fields(value,['type','call_id','operation','params','target']);
 if(value.type!=='app.call'||!uuid(value.call_id)||typeof value.operation!=='string'||!/^[A-Za-z0-9_.:-]{1,64}$/.test(value.operation)||!object(value.params))fail();
 bounded(value.params,64*1024,8,4096);
 const target=value.target;
 fields(target,['workspace_id','tab_id','pane_id','instance_id','run_id','registration_version','extension_key']);
 bounded(target,5120,2,16);
 if(!['workspace_id','tab_id','pane_id','instance_id','run_id','registration_version'].every(key=>uuid(target[key])))fail();
 if(typeof target.extension_key!=='string'||!target.extension_key.length||/[\u0000-\u001f\u007f-\u009f]/.test(target.extension_key))fail();
 if(Buffer.byteLength(target.extension_key)>2048)fail('ObservationLimit');
 return value;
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
 return freeze(validateAppCall(parseJSON(encodeJSON(value.value,70*1024))));
}
