import * as fs from 'node:fs/promises';
import {dirname,join,resolve,relative,isAbsolute,basename} from 'node:path';
import assert from 'node:assert/strict';
const inside=(base,path)=>{const rel=relative(base,path);return rel==='' || (rel!=='..'&&!rel.startsWith('..'+(process.platform==='win32'?'\\':'/'))&&!isAbsolute(rel));};
// Resolve the closest existing ancestor before creating any directories.
export async function checkOutputBoundary(reference,output) {
 const root=await fs.realpath(reference),out=resolve(output);
 assert(!inside(root,out),'output must be outside reference checkout');
 let ancestor=out;const tail=[];
 for(;;) {
  try {const actual=join(await fs.realpath(ancestor),...tail);assert(!inside(root,actual),'output resolves into reference');return;}
  catch(error) {if(error.code!=='ENOENT')throw error;const parent=dirname(ancestor);assert.notEqual(parent,ancestor);tail.unshift(basename(ancestor));ancestor=parent;}
 }
}
export async function installOutputs(output,outputs,ops=fs) {
 const out=resolve(output);await ops.mkdir(dirname(out),{recursive:true});
 let existing;
 try {existing=await ops.readdir(out);assert(existing.every(name=>Object.hasOwn(outputs,name)),'output contains unmanaged files');}catch(error) {if(error.code!=='ENOENT')throw error;}
 const stage=await ops.mkdtemp(join(dirname(out),'.contract-stage-'));
 const backup=await ops.mkdtemp(join(dirname(out),'.contract-backup-'));
 let oldMoved=false,installed=false;
 try {
  for(const [name,text] of Object.entries(outputs))await ops.writeFile(join(stage,name),text);
  if(existing){await ops.rename(out,join(backup,'previous'));oldMoved=true;}
  try {await ops.rename(stage,out);installed=true;}
  catch(error) {
   if(oldMoved) {
    try {await ops.rename(join(backup,'previous'),out);oldMoved=false;}
    catch(restoreError) {throw new AggregateError([error,restoreError],`output replacement failed; previous output retained at ${backup}`);}
   }
   throw error;
  }
 } finally {
  if(!installed)await ops.rm(stage,{recursive:true,force:true});
  if(installed || !oldMoved)await ops.rm(backup,{recursive:true,force:true});
 }
}
