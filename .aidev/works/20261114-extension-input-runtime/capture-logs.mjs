import {readFile,writeFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {createRequire} from 'node:module';
import {resolve,join} from 'node:path';
import {execFileSync} from 'node:child_process';
import {StringDecoder} from 'node:string_decoder';
import assert from 'node:assert/strict';
const root=resolve(process.argv[2]),output=resolve(process.argv[3]);
const head=execFileSync('git',['-C',root,'rev-parse','HEAD'],{encoding:'utf8'}).trim();assert.equal(head,'176b20258b2082fa92b70abebc07e08e3023caef');assert.equal(execFileSync('git',['-C',root,'status','--porcelain','--untracked-files=no'],{encoding:'utf8'}).trim(),'');
const ts=createRequire(join(root,'package.json'))('typescript');
const paths=['packages/protocol/src/extension.ts','packages/server/src/extensions/ExtensionProcess.ts'];
const texts=await Promise.all(paths.map(p=>readFile(join(root,p),'utf8')));const trees=texts.map((s,i)=>ts.createSourceFile(paths[i],s,ts.ScriptTarget.Latest,true));
const sha=s=>createHash('sha256').update(s).digest('hex');
function constant(tree,name){for(const s of tree.statements)if(ts.isVariableStatement(s))for(const d of s.declarationList.declarations)if(d.name.getText(tree)===name)return 'const '+name+' = '+d.initializer.getText(tree)+';';throw Error(name);}
const cls=trees[1].statements.find(n=>ts.isClassDeclaration(n)&&n.name.text==='ExtensionProcess');
const members=['cutCarry','flushCarry','pushLog','log'].map(name=>{const m=cls.members.find(m=>m.name?.getText(trees[1])===name);assert(m,name);return m.getText(trees[1]);}).join('\n');
const wrapped=[constant(trees[0],'EXTENSION_LOG_LINES_MAX'),constant(trees[0],'EXTENSION_LOG_LINE_MAX_BYTES'),constant(trees[1],'BAD_LOG_CHARS'),`class Gate {decoder=new StringDecoder('utf8');carry='';ring=[];ringDropped=0;${members}\n push(data){this.carry+=this.decoder.write(data);this.cutCarry();}}`].join('\n');
const js=ts.transpileModule(wrapped,{compilerOptions:{target:ts.ScriptTarget.ES2022,module:ts.ModuleKind.None}}).outputText;
const Gate=new Function('StringDecoder',js+';return Gate;')(StringDecoder);const units=s=>Array.from({length:s.length},(_,i)=>s.charCodeAt(i));
const push=b=>({kind:'push',hex:Buffer.from(b).toString('hex')});const end={kind:'end'};const b=s=>Buffer.from(s);
const traces=[];function add(name,ops){const gate=new Gate();traces.push({name,ops,expected:ops.map(op=>{if(op.kind==='push')gate.push(Buffer.from(op.hex,'hex'));else gate.flushCarry(true);const s=gate.log();return {lines:s.lines.map(units),dropped:s.dropped};})});}
add('empty',[push([]),end]);add('newlines',[push(b('a\n\nlast\r\npartial')),push(b(' tail')),end,end]);
add('sanitize',[push(b('\0\t\r\x1b\x7f\u202a\u202e\u2066\u2069\u0085\u200b\uFEFF\n')),end]);
const encodings=[[0xe6,0x93,0x8d],[0xf0,0x9f,0x98,0x80],[0xed,0xa0,0x80],[0xe2,0x82],[0xf0,0x80,0x80,0x80],[0xff,0xc0,0xaf,0x80],[0xe2,0x82,0xff,0x41],[0xef,0xbb,0xbf]];
for(const [i,bytes] of encodings.entries())for(let split=0;split<=bytes.length;split++)add(`utf8-${i}-${split}`,[push(bytes.slice(0,split)),push(bytes.slice(split)),end]);
for(const size of [4095,4096,4097,8193]){const data=b('a'.repeat(size));const ops=[];for(let i=0;i<data.length;i+=4096)ops.push(push(data.subarray(i,i+4096)));ops.push(end);add(`no-nl-${size}`,ops);}
add('newline-truncates',[push(b('a'.repeat(4000))),push(b('b'.repeat(4000)+'\nend')),end]);
add('utf16-split-surrogate',[push(b('a'.repeat(4095))),push(b('😀Z')),end]);
add('ring-overflow',[push(b('x\n'.repeat(205)+'tail')),end]);

await writeFile(output,JSON.stringify({schemaVersion:1,sourceCommit:head,sources:paths.map((path,i)=>({path,sha256:sha(texts[i])})),node:process.version,typescript:ts.version,extraction:{membersSha256:sha(members),wrapperSha256:sha(wrapped),note:'AST member bodies unchanged; TS type erasure only. Gate supplies decoder/carry/ring and onStderr pure decoding, excluding timers and process state.'},limits:{lines:200,utf16Units:4096,inputChunkBytes:4096},traces},null,2)+'\n');console.log(`stderr oracle: ${traces.length} traces`);
