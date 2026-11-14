import {readFile,writeFile,mkdir} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {pathToFileURL} from 'node:url';
const source='/workspaces/sodashitsu-main-live-assistant-agents/packages/protocol/src/frames.ts';
const hash=createHash('sha256').update(await readFile(source)).digest('hex');
if(hash!=='f66ae0903cd7dcbe2fb8481f6a0468b118c9e965a9a4b56d4306af6961d5662f')throw Error('Reference source changed');
const m=await import(pathToFileURL(source).href),cases=[],encodes=[];
function normalize(value){return JSON.parse(JSON.stringify(value,(_key,v)=>v instanceof Uint8Array?[...v]:v));}
function add(name,bytes){const hex=Buffer.from(bytes).toString('hex');try{cases.push({name,hex,expected:normalize(m.decodeFrame(Uint8Array.from(bytes)))});}catch(e){cases.push({name,hex,error:{name:e.name,message:e.message}});}}
function encoded(name,kind,paneId,body){try{const bytes=kind==='output'?m.encodeOutputFrame(paneId,Uint8Array.from(body)):kind==='input'?m.encodeInputFrame(paneId,Uint8Array.from(body)):m.encodeSnapshotFrame(paneId,body.cols,body.rows,body.text);encodes.push({name,kind,paneId,body,hex:Buffer.from(bytes).toString('hex')});add(name,bytes);}catch(e){encodes.push({name,kind,paneId,body,error:{name:e.name,message:e.message}});}}
const id='11111111-2222-4333-8444-555555555555';
encoded('raw-output','output',id,[0,27,255,192,128]);encoded('raw-input','input',id,[13,10,0,128,255]);
encoded('japanese-snapshot','snapshot',id,{cols:132,rows:43,text:'\x1b[31m操舵室😀'});
encoded('empty-id','output','',[]);encoded('max-id-ascii','input','a'.repeat(255),[1]);encoded('max-id-utf8','input','あ'.repeat(85),[2]);
encoded('oversize-id-ascii','output','a'.repeat(256),[]);encoded('oversize-id-utf8','input','あ'.repeat(86),[]);
encoded('zero-size','snapshot','',{cols:0,rows:0,text:''});encoded('max-size','snapshot',id,{cols:65535,rows:65535,text:'\r\n'});
encoded('bom-encoded-id','output','\ufeffid',[1]);encoded('bom-encoded-text','snapshot',id,{cols:1,rows:2,text:'\ufeff\ufefftext'});
for(const [name,b] of [['empty',[]],['one-byte',[1]],['truncated-id',[1,2,65]],['truncated-snapshot',[2,0,80,0,24]],['unknown',[255,0]],['unknown-truncated-id',[255,2]]])add(name,b);
for(const [n,b] of [['bom',[239,187,191]],['double-bom',[239,187,191,239,187,191]],['bad',[255]],['overlong',[192,128]],['surrogate',[237,160,128]],['incomplete',[240,159,152]],['mixed',[226,130,65]],['beyond-unicode',[244,144,128,128]]]){add('id-'+n,[1,b.length,...b,17]);add('snapshot-'+n,[2,0,80,0,24,0,...b]);}
let seed=0x5ada2026;const random=()=>{seed^=seed<<13;seed^=seed>>>17;seed^=seed<<5;return seed>>>0;};
for(let i=0;i<256;i++){const bytes=Array.from({length:random()%80},()=>random()&255);if(bytes.length>=2&&i%2===0){bytes[0]=1+random()%3;bytes[1]=random()%Math.min(bytes.length,12);}add('random-'+i,bytes);}
await mkdir('fixtures',{recursive:true});
await writeFile('fixtures/binary-frames.json',JSON.stringify({schemaVersion:1,sourceCommit:'176b20258b2082fa92b70abebc07e08e3023caef',source,sourceFileSha256:hash,oracleRuntime:process.version,normalization:'Uint8Array -> JSON byte array; no string/error normalization',limitations:['encode API corpus accepts valid Rust UTF-8 strings and u16 geometry; no JS number coercion/lone UTF-16 surrogate API'],cases,encodes},null,2)+'\n');
console.log(JSON.stringify({decodeCases:cases.length,encodeCases:encodes.length,sourceFileSha256:hash}));
