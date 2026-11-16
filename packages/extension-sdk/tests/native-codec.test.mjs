import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync,rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join,isAbsolute } from 'node:path';
import { decodeHostLine,requestLine,READ_BYTES,WRITE_BYTES } from '../src/wire.mjs';
const binary=process.env.SODA_NODE_CODEC_BIN;
assert(binary&&isAbsolute(binary),'build native codec peer; set SODA_NODE_CODEC_BIN (scripts/smoke --node-sdk)');
function peer(mode,input){
  const cwd=mkdtempSync(join(tmpdir(),'soda-node-codec-'));
  try{
    const env=Object.fromEntries(['PATH','LANG','LC_ALL','TZ'].filter(key=>process.env[key]!==undefined).map(key=>[key,process.env[key]]));env.HOME=cwd;
    const output=execFileSync(binary,[mode],{input,cwd,env,timeout:10000,maxBuffer:16*1024*1024});
    assert.equal(output.at(-1),10);return decodeHostLine(output.subarray(0,-1));
  }finally{rmSync(cwd,{recursive:true,force:true});}
}
test('actual native parser and reply producer preserve Node values and SDK correlation IDs',()=>{
  const value=JSON.parse('{"__proto__":{"ok":true},"text":"日本語😀\\u0000"}');
  value.numbers=[18446744073709551615n,-9223372036854775808n,-0,0.5544344855730212,1.7976931348623157e308,5e-324];
  const request=requestLine('echo',value),reply=peer('echo',request.bytes);
  assert.equal(reply.id,request.id);assert.deepEqual(reply.result,value);
  assert.equal(peer('echo',requestLine('echo',undefined).bytes).result,undefined);
  assert.equal(peer('null',requestLine('echo',undefined).bytes).result,null);
  assert.equal(peer('error',requestLine('echo',undefined).bytes).error.code,'unsupported');
});
test('native host accepts the exact four-MiB request and produces an eight-MiB-minus-one reply',()=>{
  const empty=requestLine('echo',{text:''});
  const request=requestLine('echo',{text:'x'.repeat(WRITE_BYTES-(empty.bytes.length-1))});
  assert.equal(request.bytes.length,WRITE_BYTES+1);
  assert.equal(peer('echo',request.bytes).result.text.length,WRITE_BYTES-(empty.bytes.length-1));
  const large=peer('large',undefined);assert.equal(large.kind,'reply');assert(large.result.length>WRITE_BYTES);
  assert.equal(Buffer.byteLength(JSON.stringify({type:'ext.result',id:large.id,ok:true,result:large.result})),READ_BYTES);
});
