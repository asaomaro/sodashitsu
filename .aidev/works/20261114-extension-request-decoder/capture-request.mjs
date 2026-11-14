import {readFile,writeFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {createRequire} from 'node:module';
import {resolve,join} from 'node:path';
import {execFileSync} from 'node:child_process';
import assert from 'node:assert/strict';
const root=resolve(process.argv[2]),output=resolve(process.argv[3]);
assert.equal(execFileSync('git',['-C',root,'rev-parse','HEAD'],{encoding:'utf8'}).trim(),'176b20258b2082fa92b70abebc07e08e3023caef','reference HEAD differs');
assert.equal(execFileSync('git',['-C',root,'status','--porcelain','--untracked-files=no'],{encoding:'utf8'}).trim(),'','reference tracked files are dirty');
const ts=createRequire(join(root,'package.json'))('typescript');
const files=['packages/protocol/src/extension.ts','packages/server/src/extensions/ExtensionProcess.ts'];
const texts=await Promise.all(files.map(p=>readFile(join(root,p),'utf8')));
const trees=texts.map((text,i)=>ts.createSourceFile(files[i],text,ts.ScriptTarget.Latest,true));
const sha=x=>createHash('sha256').update(x).digest('hex');
const functionText=(tree,name)=>{const node=tree.statements.find(n=>ts.isFunctionDeclaration(n)&&n.name.text===name);assert(node,name);return node.getText(tree);};
const constant=name=>{
 for(const s of trees[0].statements)if(ts.isVariableStatement(s))for(const d of s.declarationList.declarations)if(d.name.getText(trees[0])===name){assert(d.initializer);return 'const '+name+' = '+d.initializer.getText(trees[0])+';';}
 throw Error('missing '+name);
};
const processClass=trees[1].statements.find(n=>ts.isClassDeclaration(n)&&n.name.text==='ExtensionProcess');
const member=name=>{const node=processClass.members.find(n=>n.name?.getText(trees[1])===name);assert(node,name);return node.getText(trees[1]);};
const parseSource=[constant('EXTENSION_METHOD_NAME_MAX'),constant('EXTENSION_REQUEST_ID_MAX'),constant('EXTENSION_BAD_LINES_MAX'),functionText(trees[0],'isPlainObject'),functionText(trees[0],'parseExtRequest'),functionText(trees[1],'errorKind')].join('\n');
const gateMembers=[member('handleItem'),member('badLine')].join('\n');
const wrapped=parseSource+`\nexport class Gate {
 badLines=0;stopped=false;invoked=0;errors=[];throwNext=false;
 logger={warn(){}};fields(x){return x;}
 handlers={onRequest:()=>{this.invoked++;if(this.throwNext)throw Error('fixture handler failure');}};
 send(line){this.errors.push(line);}stop(){this.stopped=true;}
 ${gateMembers}
 step(op){const n=this.errors.length;if(!this.stopped){this.throwNext=op.throw===true;this.handleItem(op.item);}return {badLines:this.badLines,stopped:this.stopped,invoked:this.invoked,error:this.errors.length>n?this.errors.at(-1):null};}
}`;
const compiled=ts.transpileModule(wrapped,{compilerOptions:{target:ts.ScriptTarget.ES2022,module:ts.ModuleKind.ES2022}}).outputText;
const {parseExtRequest,Gate}=await import('data:text/javascript;base64,'+Buffer.from(compiled).toString('base64'));
const units=s=>Array.from({length:s.length},(_,i)=>s.charCodeAt(i));
const bits=n=>{const buffer=new ArrayBuffer(8),v=new DataView(buffer);v.setFloat64(0,n,false);return v.getBigUint64(0,false).toString(16).padStart(16,'0');};
const inputs=[];
const add=(name,text)=>inputs.push({name,text});
for(const text of ['', 'nope','{','NaN','Infinity','+1','01','0x1','true','false','null','0','1e400','[]','"s"','{}','\ufeff{"method":"m"}'])add('syntax/root-'+inputs.length,text);
for(const text of ['1','null','true','[]','{}','""'])add('method-type-'+inputs.length,`{"method":${text}}`);
for(const n of [1,63,64,65])add('method-ascii-'+n,JSON.stringify({method:'a'.repeat(n)}));
for(const n of [31,32,33])add('method-emoji-'+n,JSON.stringify({method:'😀'.repeat(n)}));
for(const method of ['日本語','\0','\ufeff','a\u0301'])add('method-unicode-'+inputs.length,JSON.stringify({method}));
for(const escaped of ['\\ud800','\\udfff','\\ud800\\udfff','\\u0061'.repeat(64),'\\u0061'.repeat(65)])add('method-escaped-'+inputs.length,`{"method":"${escaped}"}`);
for(const raw of ['null','true','false','[]','{}','""','1','1.5','-0','-0.0','1e20','1e21','1e400','-1e400','1e-400','9007199254740993','1.2345678901234567e-100'])add('id-type-'+inputs.length,`{"method":"m","id":${raw}}`);
for(const n of [1,64,65])add('id-ascii-'+n,JSON.stringify({method:'m',id:'i'.repeat(n)}));
for(const n of [32,33])add('id-emoji-'+n,JSON.stringify({method:'m',id:'😀'.repeat(n)}));
for(const escaped of ['\\ud800','\\udfff','\\ud800\\udfff'])add('id-escaped-'+inputs.length,`{"method":"m","id":"${escaped}"}`);
for(const raw of ['{}','{"a":1}','{"n":1e400,"\\ud800":"\\udfff"}','[]','null','true','1e400','"s"'])add('params-'+inputs.length,`{"method":"m","params":${raw}}`);
for(const text of [
 '{"method":1,"method":"m"}', '{"method":"m","method":1}',
 '{"method":"first","metho\\u0064":"last"}', '{"metho\\u0064":"first","method":"last"}',
 '{"method":"m","id":null,"id":1}', '{"method":"m","params":null,"params":{}}',
 '{"method":"m","params":{},"params":null}', '{"__proto__":{"method":"m"}}',
 '{"__proto__":{"polluted":true},"method":"m","params":{"__proto__":{"x":1}}}',
 '{"\\ud800":1e400,"method":"m","ignored":1e400}',
 '{"method":"m","id":undefined}', '{"method":"m",}',
])add('duplicate/unknown-'+inputs.length,text);
add('deep-array-32768','{"method":"m","params":{"deep":'+'['.repeat(32768)+'0'+']'.repeat(32768)+'}}');
const cases=inputs.map(({name,text})=>{
 const parsed=parseExtRequest(text);let expected;
 if(!parsed.ok)expected=parsed;
 else {const r=parsed.request;expected={ok:true,methodUtf16:units(r.method),id:r.id===undefined?null:typeof r.id==='number'?{kind:'number',bits:bits(r.id)}:{kind:'string',utf16:units(r.id)},paramsPresent:Object.hasOwn(r,'params')};}
 return {caseId:name,text,expected};
});
const line=(text,throws=false)=>({item:{kind:'line',text,bytes:Buffer.byteLength(text)},throw:throws});
const bad=()=>line('x');
const traces=[
 [...Array.from({length:19},bad),line('{"method":"m"}'),...Array.from({length:20},bad),line('{"method":"m"}')],
 [{item:{kind:'too_long'}},{item:{kind:'bad_utf8'}},line('{}'),line('{"method":"m"}')],
 Array.from({length:30},()=>line('{"method":"m"}',true)),
 [...Array.from({length:19},bad),line('{"method":"m"}',true),...Array.from({length:19},bad),line('{"method":"m"}')],
].map(ops=>{const g=new Gate();return {ops,expected:ops.map(op=>g.step(op))};});
await writeFile(output,JSON.stringify({schemaVersion:1,sourceCommit:execFileSync('git',['-C',root,'rev-parse','HEAD'],{encoding:'utf8'}).trim(),sources:files.map((path,i)=>({path,sha256:sha(texts[i])})),oracleRuntime:{node:process.version,typescript:ts.version},extraction:{parseSourceSha256:sha(parseSource),gateMembersSha256:sha(gateMembers),wrapperSha256:sha(wrapped),note:'AST text copied without function body changes, then TS type erasure. Gate wrapper supplies errors/stop/log/handler stubs and skips future items after stopping.'},limitations:['Envelope parse decision/header semantics and bad-line counter only. Params contents remain raw in Rust; no JS stringify normalization is asserted.','Gate wrapper excludes I/O queue/backpressure/timers/registry.'],cases,traces},null,2)+'\n');
console.log(`request oracle: ${cases.length} header cases, ${traces.length} counter traces`);
