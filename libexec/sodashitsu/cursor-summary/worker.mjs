import { readFile, realpath } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { summarize } from './runtime.mjs';

const MAX_INPUT=512*1024, MAX_PROMPT=384*1024;
const fail=reason=>({ok:false,reason});
const text=(s,max)=>typeof s==='string' && s.length>0 && Buffer.byteLength(s,'utf8')<=max && !s.includes('\0');
async function readInput() {
  let size=0; const chunks=[];
  for await (const chunk of process.stdin) { size+=chunk.length; if(size>MAX_INPUT) throw Error('limit'); chunks.push(chunk); }
  const value=JSON.parse(Buffer.concat(chunks).toString('utf8'));
  if(!value || typeof value!=='object' || Array.isArray(value) || Object.keys(value).some(k=>!['model','prompt','sdkAuthPath','cwd','store','apiKey'].includes(k))) throw Error('failed');
  if(!text(value.model,200) || !text(value.prompt,MAX_PROMPT) || !text(value.cwd,16384) || !text(value.store,16384) || (value.sdkAuthPath!==undefined && !text(value.sdkAuthPath,16384)) || (value.apiKey!==undefined && !text(value.apiKey,16384))) throw Error('failed');
  return value;
}
async function sdk() {
  const base=dirname(fileURLToPath(import.meta.url));
  const dir=join(base,'node_modules','@cursor','sdk');
  const entry=join(dir,'dist','esm','index.js');
  const manifest=join(dir,'package.json');
  const canonicalBase=await realpath(base);
  if(await realpath(dir)!==join(canonicalBase,'node_modules','@cursor','sdk') || await realpath(entry)!==join(canonicalBase,'node_modules','@cursor','sdk','dist','esm','index.js') || await realpath(manifest)!==join(canonicalBase,'node_modules','@cursor','sdk','package.json')) throw Error('unavailable');
  const packageInfo=JSON.parse(await readFile(manifest,'utf8'));
  if(packageInfo.name!=='@cursor/sdk' || packageInfo.version!=='1.3.1') throw Error('unavailable');
  return import(pathToFileURL(entry).href);
}
const controller=new AbortController();
process.once('SIGTERM',()=>controller.abort());
console.log=console.info=console.warn=console.error=console.debug=()=>{};
let result;
try { const input=await readInput(); let library; try { library=await sdk(); } catch { throw Error('unavailable'); } result=await summarize(library,input,controller.signal); }
catch(error) { result=fail(controller.signal.aborted?'cancelled':['limit','unavailable'].includes(error?.message)?error.message:'failed'); }
process.stdout.write(JSON.stringify(result)+'\n');
