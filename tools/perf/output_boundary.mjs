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
