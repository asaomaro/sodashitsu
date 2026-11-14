import {readFile,writeFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {resolve,join} from 'node:path';
import {execFileSync} from 'node:child_process';
import assert from 'node:assert/strict';
import {checkOutputBoundary} from '../../../tools/compat/output.mjs';
const [referenceArg,outputArg]=process.argv.slice(2);assert(referenceArg&&outputArg,'REFERENCE OUTPUT required');
const reference=resolve(referenceArg),output=resolve(outputArg);await checkOutputBoundary(reference,output);
const git=(...args)=>execFileSync('git',['-C',reference,...args],{encoding:'utf8'});
const head=git('rev-parse','HEAD').trim();assert.equal(head,'176b20258b2082fa92b70abebc07e08e3023caef');assert.equal(git('status','--porcelain','--untracked-files=no').trim(),'');
const sources={};for(const file of ['packages/protocol/src/extension.ts','packages/server/src/extensions/ExtensionApi.ts','packages/server/src/extensions/ExtensionProcess.ts'])sources[file]=createHash('sha256').update(await readFile(join(reference,file))).digest('hex');
const numeric=[];let state=0x9e3779b97f4a7c15n;const mask=(1n<<64n)-1n;
for(let i=0;i<4096;i++){state^=(state<<13n)&mask;state^=state>>7n;state^=(state<<17n)&mask;state&=mask;const b=Buffer.alloc(8);b.writeBigUInt64LE(state);const value=b.readDoubleLE();if(Number.isFinite(value))numeric.push({name:`bits-${i}`,input:value.toString()});}
const boundaries=['-0','-0.0','1e400','-1e400','1e-400','-1e-400','9007199254740993','1000000000000000100','1e20','1e21','1e-6','1e-7','5e-324','4e-324','2.4703282292062327e-324','2.4703282292062328e-324','1.7976931348623157e308','1.7976931348623159e308','1e'+'9'.repeat(4096),'0e'+'9'.repeat(4096),'1e'+'0'.repeat(4096),'-1e-'+'9'.repeat(4096),'0.'+'0'.repeat(4096)+'1','1'+'0'.repeat(4096)];
for(const [i,input] of boundaries.entries())numeric.push({name:`boundary-${i}`,input});
for(const c of numeric){const value=JSON.parse(c.input),b=Buffer.alloc(8);b.writeDoubleLE(value);c.expected=JSON.stringify(value);c.bits=b.readBigUInt64LE().toString(16).padStart(16,'0');}
const values=['',...Array.from({length:32},(_,i)=>String.fromCharCode(i)),'"\\/','\u007f','\ufeff','\u2028\u2029','日本語','😀','\ud800','\udfff','a\ud800b','\ud800\ud800\udc00','\udc00\ud800'];
const strings=values.map((value,i)=>({name:`string-${i}`,input:JSON.stringify(value),units:Array.from({length:value.length},(_,n)=>value.charCodeAt(n)),expected:JSON.stringify(value)}));
for(const [i,input] of ['"\\/\\u0041\\n"','"\\ud83d\\ude00"','"\\uFEFF"'].entries()){const value=JSON.parse(input);strings.push({name:`escaped-${i}`,input,units:Array.from({length:value.length},(_,n)=>value.charCodeAt(n)),expected:JSON.stringify(value)});}

const containerInputs=['null','true','false','[]','{}','[true,false,null,-0,1e400,-1e400,1e20,1e-7]',' { "b" : [1.0,{"z":2,"a":3}], "a":0 } ','{"a":1,"b":2,"a":3,"2":4,"1":5,"2":6}','{"\\u0061":1,"a":2}','{"\\ud800":1,"\\ud800":2,"\\udc00":3}','{"":1,"x":2,"":3}','{"__proto__":{"polluted":true},"constructor":1,"__proto__":2}','{"2":0,"10":1,"1":2,"01":3,"0":4,"4294967294":5,"4294967295":6,"-0":7,"4294967296":8,"18446744073709551616":9}','{"x":[1,{"ignored":[2,3]}],"a":0,"x":{"chosen":[4,5]}}','[[[],{}],{},[[],[null]]]'];
let random=0x12345678;const next=()=>{random^=random<<13;random^=random>>>17;random^=random<<5;return random>>>0;};
const keys=['a','b','2','10','01','0','4294967294','4294967295','__proto__','constructor','',String.fromCharCode(0xd800),'😀','\\u0061','same-prefix-0','same-prefix-1'];
const leaf=['null','true','false','-0','1e400','9007199254740993','1e20','1e-7','"\\ud800"','"😀"','"\\n"'];
function tree(depth){if(depth===0||next()%3===0)return leaf[next()%leaf.length];if(next()%2===0)return '['+Array.from({length:next()%5},()=>tree(depth-1)).join(',')+']';return '{'+Array.from({length:next()%6},()=>JSON.stringify(keys[next()%keys.length])+':'+tree(depth-1)).join(',')+'}';}
for(let i=0;i<128;i++)containerInputs.push(tree(5));
const containers=containerInputs.map((input,i)=>({name:`container-${i}`,input,expected:JSON.stringify(JSON.parse(input))}));
const deep=[];
for(const depth of [128,1024,4096,32768,131072])for(const kind of ['array','object']){const input=(kind==='array'?'[':'{"x":').repeat(depth)+'0'+(kind==='array'?']':'}').repeat(depth);assert.equal(JSON.stringify(JSON.parse(input)),input);deep.push({kind,depth,expectedSameAsInput:true,bytes:Buffer.byteLength(input)});}
await writeFile(output,JSON.stringify({head,node:process.version,v8:process.versions.v8,sources,transformation:'Primitive oracle uses unchanged Node JSON.parse/JSON.stringify builtins only; source hashes identify the eventual request/response boundary. No server entrypoints or extension execution.',numeric,strings,containers,deep},null,2)+'\n');
console.log(`JSON primitives oracle: ${numeric.length} numbers, ${strings.length} strings, ${containers.length} containers, ${deep.length} deep`);
