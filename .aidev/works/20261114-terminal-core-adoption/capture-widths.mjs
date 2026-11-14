import { createRequire } from 'node:module';
import { readFile, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import assert from 'node:assert/strict';
import { checkOutputBoundary } from '../../../tools/compat/output.mjs';
const [reference,destination]=process.argv.slice(2);assert(reference&&destination);
const ref=resolve(reference),out=resolve(destination);await checkOutputBoundary(ref,out);
const git=(...args)=>execFileSync('git',['-C',ref,...args],{encoding:'utf8'}).trim();
assert.equal(git('rev-parse','HEAD'),'176b20258b2082fa92b70abebc07e08e3023caef');assert.equal(git('status','--porcelain','--untracked-files=no'),'');
const require=createRequire(join(ref,'packages/tui/package.json'));
const {Terminal}=require('@xterm/headless');const {Unicode11Addon}=require('@xterm/addon-unicode11');
const term=new Terminal({cols:2,rows:1,allowProposedApi:true});term.loadAddon(new Unicode11Addon());
const profiles={};
for(const version of ['6','11']) {
 term.unicode.activeVersion=version;
 const runs=[];let start=0,previous;
 for(let cp=0;cp<=0x10ffff;cp++){
  const width=term._core.unicodeService.wcwidth(cp);assert([0,1,2].includes(width));
  if(previous!==undefined && width!==previous){runs.push([start,cp-1,previous]);start=cp;}
  previous=width;
 }
 runs.push([start,0x10ffff,previous]);profiles[version]=runs;
}
term.dispose();
const sha=s=>createHash('sha256').update(s).digest('hex');const sources={};for(const name of ['@xterm/headless','@xterm/addon-unicode11'])sources[name]={version:require(name+'/package.json').version,bundle_sha256:sha(await readFile(require.resolve(name)))};
await writeFile(out,JSON.stringify({head:git('rev-parse','HEAD'),node:process.version,sources,note:'Exhaustive scalar/codepoint queries to the original width providers, 0..0x10ffff including surrogate slots. Not a grapheme-width or renderer equivalence claim.',profiles},null,2)+'\n');
console.log('width oracle: 1114112 codepoints per profile; runs',Object.fromEntries(Object.entries(profiles).map(([k,v])=>[k,v.length])));
