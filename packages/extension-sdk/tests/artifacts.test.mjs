import { test } from 'node:test';
import assert from 'node:assert/strict';
import { inspect } from 'node:util';
import { statSync } from 'node:fs';
import { artifactStamp, artifactOpen, artifactClose, SdkError } from '../src/index.mjs';
const id='9909396f-0463-4099-82af-95ac6815ec65';
const stamp=()=>({size:'7',device:'18446744073709551615',inode:'18446744073709551615',modified_seconds:'-1',modified_nanos:999999999});
const params=()=>({pane_id:id,instance_id:id,path:'output/report.html',kind:'html',stamp:stamp()});
const token='a'.repeat(64);
const result=()=>({token,path:`/display-artifacts/${token}`,expires_in_ms:900000});
test('exact BigIntStats and negative subsecond epochs',()=>{
 assert.deepEqual(artifactStamp({size:7n,dev:(1n<<64n)-1n,ino:(1n<<64n)-1n,mtimeNs:-1n}),stamp());
 const stat=statSync(import.meta.filename,{bigint:true}),s=artifactStamp(stat);
 assert.equal(s.inode,String(stat.ino));assert.equal(BigInt(s.modified_seconds)*1000000000n+BigInt(s.modified_nanos),stat.mtimeNs);
 assert.throws(()=>artifactStamp({size:7,dev:1n,ino:1n,mtimeNs:0n}),SdkError);
});
test('known reference open close preserves exact values and hides bearer diagnostics',async()=>{
 const calls=[],session={async call(...args){calls.push(args);return args[0]==='artifact.open'?result():{};}};
 const reference=await artifactOpen(session,params());
 assert.equal(reference.path,result().path);assert.equal(reference.expires_in_ms,900000);
 assert(!inspect(reference).includes(token));assert(!JSON.stringify(reference).includes(token));
 await artifactClose(session,reference);
 assert.deepEqual(calls.map(c=>c.slice(0,2)),[['artifact.open',params()],['artifact.close',{token}]]);
 await assert.rejects(artifactClose(session,{path:reference.path}),{kind:'InvalidInput'});
});
test('invalid selection is rejected before transport and getters are not evaluated',async()=>{
 let calls=0;const session={call(){calls++;throw Error('transport must not run');}};
 for(const path of ['../x','/x','x//y','x/./y','C:x','x\\y'])await assert.rejects(artifactOpen(session,{...params(),path}));
 for(const patch of [{pane_id:'bad'},{extra:true},{stamp:{...stamp(),inode:1}},{stamp:{...stamp(),modified_nanos:1000000000}},{stamp:{...stamp(),modified_nanos:-0}}])await assert.rejects(artifactOpen(session,{...params(),...patch}));
 let reads=0;const bad={...params()};Object.defineProperty(bad,'path',{enumerable:true,get(){reads++;return 'x';}});
 await assert.rejects(artifactOpen(session,bad));assert.equal(reads,0);assert.equal(calls,0);
});
test('strict reference rejects changed path lifetime and additional fields',async()=>{
 for(const patch of [{path:'/ws'},{token:'A'.repeat(64)},{expires_in_ms:900001},{extra:true}]){
  await assert.rejects(artifactOpen({call:async()=>({...result(),...patch})},params()),{kind:'Protocol'});
 }
});
test('unknown result is never retried or converted to successful open',async()=>{
 let calls=0;await assert.rejects(artifactOpen({async call(){calls++;throw new SdkError('OutcomeUnknown');}},params()),{kind:'OutcomeUnknown'});assert.equal(calls,1);
});
