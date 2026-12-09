import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, mkdir, copyFile, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
const here=dirname(fileURLToPath(import.meta.url));
const input={model:'fixture',prompt:'fixture',cwd:'/tmp',store:'/tmp/private-store',apiKey:'fixture-key'};
async function tree(fn){const root=await mkdtemp(join(tmpdir(),'cursor-worker-test-'));try {const worker=join(root,'libexec','sodashitsu','cursor-summary');await mkdir(worker,{recursive:true});for(const f of ['worker.mjs','runtime.mjs']) await copyFile(join(here,f),join(worker,f));await fn(root,worker);}finally{await rm(root,{recursive:true,force:true});}}
function invoke(worker){const result=spawnSync(process.execPath,[join(worker,'worker.mjs')],{cwd:tmpdir(),input:JSON.stringify(input),encoding:'utf8',env:{PATH:process.env.PATH,HOME:tmpdir(),NODE_PATH:'/not/used'}});assert.equal(result.status,0);assert.equal(result.stderr,'');return JSON.parse(result.stdout);}
test('missing SDK does not resolve ancestor module',async()=>tree(async(root,worker)=>{const ancestor=join(root,'node_modules','@cursor','sdk','dist','esm');await mkdir(ancestor,{recursive:true});await writeFile(join(ancestor,'index.js'),"throw Error('must not import');");assert.deepEqual(invoke(worker),{ok:false,reason:'unavailable'});}));
test('wrong locally installed version is unavailable',async()=>tree(async(_root,worker)=>{const sdk=join(worker,'node_modules','@cursor','sdk');await mkdir(join(sdk,'dist','esm'),{recursive:true});await writeFile(join(sdk,'package.json'),JSON.stringify({name:'@cursor/sdk',version:'1.2.3'}));await writeFile(join(sdk,'dist','esm','index.js'),"throw Error('must not import');");assert.deepEqual(invoke(worker),{ok:false,reason:'unavailable'});}));
test('same-layout fixture SDK works from another cwd',async()=>tree(async(_root,worker)=>{const sdk=join(worker,'node_modules','@cursor','sdk');await mkdir(join(sdk,'dist','esm'),{recursive:true});await writeFile(join(sdk,'package.json'),JSON.stringify({name:'@cursor/sdk',version:'1.3.1',type:'module'}));await writeFile(join(sdk,'dist','esm','index.js'),`export class JsonlLocalAgentStore { constructor(){} }\nexport const tempFs=()=>({});\nexport class Agent { static async create(){return {async send(){return {async *stream(){},async wait(){return {status:'finished',result:'fixture'}},async cancel(){}}},async close(){}}} }`);assert.deepEqual(invoke(worker),{ok:true,text:'fixture'});}));
