import {readFile,writeFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {createRequire} from 'node:module';
import {resolve,join} from 'node:path';
import {execFileSync} from 'node:child_process';
import assert from 'node:assert/strict';
import {checkOutputBoundary} from '../../../tools/compat/output.mjs';
const [referenceArg,outputArg]=process.argv.slice(2);assert(referenceArg&&outputArg,'REFERENCE OUTPUT required');
const reference=resolve(referenceArg),output=resolve(outputArg);await checkOutputBoundary(reference,output);
const git=(...args)=>execFileSync('git',['-C',reference,...args],{encoding:'utf8'});
const head=git('rev-parse','HEAD').trim();assert.equal(head,'176b20258b2082fa92b70abebc07e08e3023caef');assert.equal(git('status','--porcelain','--untracked-files=no').trim(),'');
const sources={};for(const file of ['packages/protocol/src/extension.ts','packages/server/src/extensions/ExtensionApi.ts','packages/server/src/extensions/ExtensionProcess.ts','packages/protocol/src/errors.ts'])sources[file]=createHash('sha256').update(await readFile(join(reference,file))).digest('hex');
const numeric=[];let state=0x9e3779b97f4a7c15n;const mask=(1n<<64n)-1n;
for(let i=0;i<4096;i++){state^=(state<<13n)&mask;state^=state>>7n;state^=(state<<17n)&mask;state&=mask;const b=Buffer.alloc(8);b.writeBigUInt64LE(state);const value=b.readDoubleLE();if(Number.isFinite(value))numeric.push({name:`bits-${i}`,input:value.toString()});}
const boundaries=['-0','-0.0','1e400','-1e400','1e-400','-1e-400','9007199254740993','1000000000000000100','1e20','1e21','1e-6','1e-7','5e-324','4e-324','2.4703282292062327e-324','2.4703282292062328e-324','1.7976931348623157e308','1.7976931348623159e308','1e'+'9'.repeat(4096),'0e'+'9'.repeat(4096),'1e'+'0'.repeat(4096),'-1e-'+'9'.repeat(4096),'0.'+'0'.repeat(4096)+'1','1'+'0'.repeat(4096)];
for(const [i,input] of boundaries.entries())numeric.push({name:`boundary-${i}`,input});
for(const c of numeric){const value=JSON.parse(c.input),b=Buffer.alloc(8);b.writeDoubleLE(value);c.expected=JSON.stringify(value);c.bits=b.readBigUInt64LE().toString(16).padStart(16,'0');}
const values=['',...Array.from({length:32},(_,i)=>String.fromCharCode(i)),'"\\/','\u007f','\ufeff','\u2028\u2029','日本語','😀','\ud800','\udfff','a\ud800b','\ud800\ud800\udc00','\udc00\ud800'];
const strings=values.map((value,i)=>({name:`string-${i}`,input:JSON.stringify(value),units:Array.from({length:value.length},(_,n)=>value.charCodeAt(n)),expected:JSON.stringify(value)}));
for(const [i,input] of ['"\\/\\u0041\\n"','"\\ud83d\\ude00"','"\\uFEFF"'].entries()){const value=JSON.parse(input);strings.push({name:`escaped-${i}`,input,units:Array.from({length:value.length},(_,n)=>value.charCodeAt(n)),expected:JSON.stringify(value)});}

const containerInputs=['null','true','false','[]','{}','[true,false,null,-0,1e400,-1e400,1e20,1e-7]',' { "b" : [1.0,{"z":2,"a":3}], "a":0 } ','{"a":1,"b":2,"a":3,"2":4,"1":5,"2":6}','{"\\u0061":1,"a":2}','{"\\ud800":1,"\\ud800":2,"\\udc00":3}','{"":1,"x":2,"":3}','{"__proto__":{"polluted":true},"constructor":1,"__proto__":2}','{"2":0,"10":1,"1":2,"01":3,"0":4,"4294967294":5,"4294967295":6,"-0":7,"4294967296":8,"18446744073709551616":9}','{"x":[1,{"ignored":[2,3]}],"a":0,"x":{"chosen":[4,5]}}','[[[],{}],{},[[],[null]]]'];
let random=0x12345678;const next=()=>{random^=random<<13;random^=random>>>17;random^=random<<5;return random>>>0;};
const keys=['a','b','2','10','01','0','4294967294','4294967295','__proto__','constructor','',String.fromCharCode(0xd800),'😀','\\u0061','same-prefix-0','same-prefix-1'];
const leaf=['null','true','false','-0','1e400','9007199254740993','1e20','1e-7','"\\ud800"','"😀"','"\\n"'];
function tree(depth){if(depth===0||next()%3===0)return leaf[next()%leaf.length];if(next()%2===0)return '['+Array.from({length:next()%5},()=>tree(depth-1)).join(',')+']';return '{'+Array.from({length:next()%6},()=>JSON.stringify(keys[next()%keys.length])+':'+tree(depth-1)).join(',')+'}';}
for(let i=0;i<128;i++)containerInputs.push(tree(5));
const containers=containerInputs.map((input,i)=>({name:`container-${i}`,input,expected:JSON.stringify(JSON.parse(input))}));
const deep=[];
for(const depth of [128,1024,4096,32768,131072])for(const kind of ['array','object']){const input=(kind==='array'?'[':'{"x":').repeat(depth)+'0'+(kind==='array'?']':'}').repeat(depth);assert.equal(JSON.stringify(JSON.parse(input)),input);deep.push({kind,depth,expectedSameAsInput:true,bytes:Buffer.byteLength(input)});}

const ts=createRequire(join(reference,'package.json'))('typescript');
const fileNames=['packages/protocol/src/extension.ts','packages/server/src/extensions/ExtensionApi.ts','packages/server/src/extensions/ExtensionProcess.ts','packages/protocol/src/errors.ts'];
const texts=await Promise.all(fileNames.map(file=>readFile(join(reference,file),'utf8')));
const trees=texts.map((text,i)=>ts.createSourceFile(fileNames[i],text,ts.ScriptTarget.Latest,true));
function fn(tree,name){const found=[];function visit(node){if(ts.isFunctionDeclaration(node)&&node.name?.text===name)found.push(node);ts.forEachChild(node,visit);}visit(tree);assert.equal(found.length,1,name);return found[0].getText(tree);}
function constant(name){for(const statement of trees[0].statements)if(ts.isVariableStatement(statement))for(const item of statement.declarationList.declarations)if(item.name.getText(trees[0])===name)return `const ${name} = ${item.initializer.getText(trees[0])};`;throw Error('missing constant');}
const rpc=trees[3].statements.find(n=>ts.isClassDeclaration(n)&&n.name.text==='RpcError').getText(trees[3]);
const cls=trees[2].statements.find(n=>ts.isClassDeclaration(n)&&n.name.text==='ExtensionProcess');
const member=name=>{const found=cls.members.find(n=>n.name?.getText(trees[2])===name);assert(found,name);return found.getText(trees[2]);};
const parseSource=[constant('EXTENSION_METHOD_NAME_MAX'),constant('EXTENSION_REQUEST_ID_MAX'),constant('EXTENSION_BAD_LINES_MAX'),fn(trees[0],'isPlainObject'),fn(trees[0],'parseExtRequest'),fn(trees[2],'errorKind')].join('\n');
const handleSource=fn(trees[1],'handle'),failSource=fn(trees[1],'fail');const gateSource=[member('handleItem'),member('badLine')].join('\n');
const wrapper=[parseSource,rpc,failSource,`export function envelope(req,out,throwKind){const deps={logger:{warn(){}}};const run=()=>{if(throwKind==='rpc')throw new RpcError(out.code,out.message);if(throwKind==='error')throw Error('synthetic private detail');return out;};${handleSource};return handle({key:'fixture'},req);}`,`export class Gate{badLines=0;sent=[];logger={warn(){}};fields(x){return x;}handlers={onRequest:()=>{if(this.throwHandler)throw Error('synthetic handler detail');}};send(line){this.sent.push(line);}stop(){} ${gateSource}}`].join('\n');
const compiled=ts.transpileModule(wrapper,{compilerOptions:{target:ts.ScriptTarget.ES2022,module:ts.ModuleKind.ES2022},reportDiagnostics:true});assert(!compiled.diagnostics?.some(d=>d.category===ts.DiagnosticCategory.Error));
const original=await import('data:text/javascript;base64,'+Buffer.from(compiled.outputText).toString('base64'));
const units=value=>Array.from({length:value.length},(_,i)=>value.charCodeAt(i));
const ids=[undefined,'"hello"','1','-0','1e20','1e21','9007199254740993','"\\ud800"',JSON.stringify('\0\ufeff'),JSON.stringify('😀'.repeat(32))];
const results=[undefined,'null','{"2":1,"1":-0,"z":1e400,"a":1,"a":2}','"\\udfff"','[]'];
const replies=[];
for(const [idIndex,id] of ids.entries()) {
 const request='{"method":"compat.echo"'+(id===undefined?'':',"id":'+id)+',"params":{}}';const parsed=original.parseExtRequest(request);assert(parsed.ok);
 for(const [resultIndex,result] of results.entries()) {const out={ok:true,result:result===undefined?undefined:JSON.parse(result)};const line=original.envelope(parsed.request,out);replies.push({name:`success-${idIndex}-${resultIndex}`,request,ok:true,result:result??null,resultAbsent:result===undefined,expected:line===null?null:JSON.stringify(line)});}
 for(const [i,[code,message,throwKind]] of [['invalid_params','bad argument',undefined],['odd\ncode','line\n"\\\ud800',undefined],['not_found','missing', 'rpc'],['ignored','synthetic detail','error']].entries()) {
  const out={ok:false,code,message};const line=original.envelope(parsed.request,out,throwKind);replies.push({name:`failure-${idIndex}-${i}`,request,ok:false,codeUnits:units(code),messageUnits:units(message),throwKind:throwKind??null,expected:line===null?null:JSON.stringify(line)});
 }
}
const faults=[['InvalidJson',{kind:'line',text:'x'}],['NotObject',{kind:'line',text:'[]'}],['Method',{kind:'line',text:'{}'}],['IdNonFinite',{kind:'line',text:'{"method":"m","id":1e400}'}],['Id',{kind:'line',text:'{"method":"m","id":true}'}],['Params',{kind:'line',text:'{"method":"m","params":null}'}],['TooLong',{kind:'too_long'}],['BadUtf8',{kind:'bad_utf8'}],['Handler',{kind:'line',text:'{"method":"m"}'}]];
const errors=faults.map(([name,item])=>{const gate=new original.Gate();gate.throwHandler=name==='Handler';gate.handleItem(item);assert.equal(gate.sent.length,1);return {name,expected:JSON.stringify(gate.sent[0])};});
const peers=replies.map(c=>{
 const params=c.ok?(c.resultAbsent?'{}':'{"value":'+c.result+'}') : JSON.stringify({failure:{code:String.fromCharCode(...c.codeUnits),message:String.fromCharCode(...c.messageUnits),kind:c.throwKind}});
 return {request:c.request.replace('"params":{}','"params":'+params),expected:c.expected};
});
const limitRequest='{"method":"compat.limit","id":"limit","params":{"value":['+Array(100).fill('1e20').join(',')+']}}';
const limitParsed=original.parseExtRequest(limitRequest);assert(limitParsed.ok);
peers.push({request:limitRequest,expected:JSON.stringify(original.envelope(limitParsed.request,{ok:false,code:'internal',message:'fixture output budget'}))});
peers.push({request:'!',expected:errors.find(c=>c.name==='InvalidJson').expected});
const sha=value=>createHash('sha256').update(value).digest('hex');const extraction={typescript:ts.version,parseSourceSha256:sha(parseSource),handleSourceSha256:sha(handleSource),failSourceSha256:sha(failSource),gateSourceSha256:sha(gateSource),rpcClassSha256:sha(rpc),wrapperSha256:sha(wrapper),note:'Original AST function/class/method text without body edits; TS type erasure only. Wrapper supplies fixed run/Outcome/throw/log/send/stop, never imports a server entrypoint.'};
await writeFile(output,JSON.stringify({head,node:process.version,v8:process.versions.v8,sources,transformation:'Value oracle uses Node JSON.parse/JSON.stringify; response/notification bodies use original AST extraction and type erasure. No server entrypoints or extension execution.',numeric,strings,containers,deep,replies,errors,peers,extraction},null,2)+'\n');
console.log(`JSON primitives oracle: ${numeric.length} numbers, ${strings.length} strings, ${containers.length} containers, ${deep.length} deep, ${replies.length} replies, ${errors.length} errors`);
