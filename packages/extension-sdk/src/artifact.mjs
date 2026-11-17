// Current artifact contract. Value checks never grant host authority.
import { inspect } from 'node:util';
import { encodeJSON, parseJSON } from './json.mjs';
import { fail } from './error.mjs';
const object=v=>v!==null&&typeof v==='object'&&!Array.isArray(v);
function keys(v,names){if(!object(v)||Object.keys(v).length!==names.length||names.some(n=>!Object.hasOwn(v,n)))fail('InvalidInput');}
const uuid=v=>typeof v==='string'&&/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/.test(v)&&v!=='00000000-0000-0000-0000-000000000000';
function decimal(v,signed=false){
 if(typeof v!=='string'||v.length>20||!(signed?/^(0|-?[1-9][0-9]*)$/:/^(0|[1-9][0-9]*)$/).test(v))fail('InvalidInput');
 const n=BigInt(v);if(n<(signed?-(1n<<63n):0n)||n>(signed?(1n<<63n)-1n:(1n<<64n)-1n))fail('InvalidInput');return n;
}
function validateStamp(v){
 keys(v,['size','device','inode','modified_seconds','modified_nanos']);
 if(decimal(v.size)>1073741824n)fail('InvalidInput');decimal(v.device);decimal(v.inode);decimal(v.modified_seconds,true);
 if(!Number.isInteger(v.modified_nanos)||Object.is(v.modified_nanos,-0)||v.modified_nanos<0||v.modified_nanos>999999999)fail('InvalidInput');
 return Object.freeze(v);
}
/** Takes node:fs BigIntStats. Negative epochs use Euclidean seconds/nanoseconds. */
export function artifactStamp(stat){
 if(!stat||!['size','dev','ino','mtimeNs'].every(k=>typeof stat[k]==='bigint'))fail('InvalidInput');
 const nanos=((stat.mtimeNs%1000000000n)+1000000000n)%1000000000n;
 return validateStamp({size:String(stat.size),device:String(stat.dev),inode:String(stat.ino),modified_seconds:String((stat.mtimeNs-nanos)/1000000000n),modified_nanos:Number(nanos)});
}
const secrets=new WeakMap();
class Reference {
 constructor(token){secrets.set(this,token);Object.freeze(this);}
 get path(){return `/display-artifacts/${secrets.get(this)}`;}
 get expires_in_ms(){return 900000;}
 [inspect.custom](){return 'ArtifactReference([redacted])';}
 toJSON(){return {type:'ArtifactReference',redacted:true};}
}
/** One request, no retry. Unknown outcomes retain only the host's finite lifetime. */
export async function artifactOpen(session,params,options){
 // Bounded duplicate-rejecting codec also rejects accessors/proxies before traversal.
 const v=parseJSON(encodeJSON(params,16384));
 keys(v,['pane_id','instance_id','path','kind','stamp']);
 if(!uuid(v.pane_id)||!uuid(v.instance_id)||!['html','text','image'].includes(v.kind))fail('InvalidInput');
 if(typeof v.path!=='string'||!v.path.length||Buffer.byteLength(v.path)>4096||/[\0\\:]/.test(v.path))fail('InvalidInput');
 const parts=v.path.split('/');if(parts.length>64||parts.some(p=>!p||p==='.'||p==='..'))fail('InvalidInput');
 validateStamp(v.stamp);
 const r=parseJSON(encodeJSON(await session.call('artifact.open',v,options),1024));
 if(!object(r)||Object.keys(r).length!==3||typeof r.token!=='string'||!/^[0-9a-f]{64}$/.test(r.token)||r.path!==`/display-artifacts/${r.token}`||r.expires_in_ms!==900000)fail('Protocol');
 return new Reference(r.token);
}
/** The server verifies this session owns the known reference. */
export async function artifactClose(session,reference,options){
 if(!secrets.has(reference))fail('InvalidInput');
 const r=await session.call('artifact.close',{token:secrets.get(reference)},options);
 const v=parseJSON(encodeJSON(r,1024));
 if(!object(v)||Object.keys(v).length!==0)fail('Protocol');
}
