import {readFile,writeFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {pathToFileURL} from 'node:url';
const source=process.argv[2];
if(!source)throw Error('Usage: node probe-frames.mjs /absolute/path/to/frames.ts');
const m=await import(pathToFileURL(source).href);
const id='11111111-2222-4333-8444-555555555555';
const samples=[['output',m.encodeOutputFrame(id,Uint8Array.from([27,91,51,49,109,255]))],['input',m.encodeInputFrame(id,new TextEncoder().encode('操舵室\r'))],['snapshot',m.encodeSnapshotFrame(id,132,43,'\x1b[31m操舵室😀')]];
const fixtures=samples.map(([name,bytes])=>({name,hex:Buffer.from(bytes).toString('hex'),decoded:m.decodeFrame(bytes)}));
for(const [name,bytes] of [['short',[]],['truncated_id',[1,4,65]],['truncated_snapshot',[2,0,80]],['unknown',[255,0]],['invalid_utf8_snapshot',[2,0,80,0,24,0,255]]]){
 try{fixtures.push({name,hex:Buffer.from(bytes).toString('hex'),decoded:m.decodeFrame(Uint8Array.from(bytes))});}
 catch(e){fixtures.push({name,hex:Buffer.from(bytes).toString('hex'),error:{name:e.name,message:e.message}});}
}
const result={node:process.version,source,sha256:createHash('sha256').update(await readFile(source)).digest('hex'),fixtures};
await writeFile(new URL('./protocol-fixtures.json',import.meta.url),JSON.stringify(result,(_k,v)=>v instanceof Uint8Array?{bytes:[...v]}:v,2)+'\n');
console.log(`Recorded ${fixtures.length} source-code observations; no server or pane started.`);
