import {test} from 'node:test';
import assert from 'node:assert/strict';
import * as fs from 'node:fs/promises';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import {checkOutputBoundary,installOutputs} from './output.mjs';
test('reject reference descendants, including symlink aliases, without creating directories',async()=>{
 const root=await fs.mkdtemp(join(tmpdir(),'soda-output-boundary-'));
 try {
  const reference=join(root,'reference');await fs.mkdir(reference);
  const alias=join(root,'alias');await fs.symlink(reference,alias);
  for(const base of [reference,alias])await assert.rejects(checkOutputBoundary(reference,join(base,'new-parent','out')));
  assert.deepEqual(await fs.readdir(reference),[]);
 }finally {await fs.rm(root,{recursive:true,force:true});}
});
test('keep previous output when both installation and restore fail',async()=>{
 const root=await fs.mkdtemp(join(tmpdir(),'soda-output-rollback-'));
 try {
  const out=join(root,'output');await fs.mkdir(out);await fs.writeFile(join(out,'data.json'),'original');
  const ops={...fs,rename:async(from,to)=>{if(to===out)throw Error('injected rename failure');return fs.rename(from,to);}};
  await assert.rejects(installOutputs(out,{'data.json':'new'},ops),AggregateError);
  const backups=(await fs.readdir(root)).filter(n=>n.startsWith('.contract-backup-'));assert.equal(backups.length,1);
  assert.equal(await fs.readFile(join(root,backups[0],'previous/data.json'),'utf8'),'original');
 }finally {await fs.rm(root,{recursive:true,force:true});}
});
test('normal replacement preserves generated data and refuses unmanaged files',async()=>{
 const root=await fs.mkdtemp(join(tmpdir(),'soda-output-normal-'));
 try {
  const out=join(root,'output');await installOutputs(out,{'data.json':'first'});await installOutputs(out,{'data.json':'second'});
  assert.equal(await fs.readFile(join(out,'data.json'),'utf8'),'second');
  await fs.writeFile(join(out,'user.txt'),'keep');await assert.rejects(installOutputs(out,{'data.json':'third'}));
  assert.equal(await fs.readFile(join(out,'user.txt'),'utf8'),'keep');
 }finally {await fs.rm(root,{recursive:true,force:true});}
});

test('CLI rejects a reference output before creating its parent',async()=>{
 const {spawnSync}=await import('node:child_process');
 const {fileURLToPath}=await import('node:url');
 const root=await fs.mkdtemp(join(tmpdir(),'soda-output-cli-'));
 try {
  const reference=join(root,'reference');await fs.mkdir(reference);
  const result=spawnSync(process.execPath,[fileURLToPath(new URL('./capture.mjs',import.meta.url)),reference,join(reference,'new-parent','out')],{encoding:'utf8'});
  assert.notEqual(result.status,0);assert.match(result.stderr,/outside reference/);
  assert.deepEqual(await fs.readdir(reference),[]);
 }finally {await fs.rm(root,{recursive:true,force:true});}
});
