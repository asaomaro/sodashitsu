#!/usr/bin/env node
// Execute only original protocol schemas, never server/CLI entrypoints.
import { readFile, writeFile, mkdir, symlink, mkdtemp, rm, realpath } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { resolve, join, dirname, relative } from 'node:path';
import { pathToFileURL, fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';
import {checkOutputBoundary,installOutputs} from './output.mjs';
import {collectEntries} from './entries.mjs';
import assert from 'node:assert/strict';

const EXPECTED_HEAD='176b20258b2082fa92b70abebc07e08e3023caef';
const [rootArg,outArg,flag]=process.argv.slice(2);
assert(rootArg && outArg && (!flag || flag==='--check'),'capture.mjs REFERENCE_ROOT OUTPUT_ROOT [--check]');
const root=await realpath(resolve(rootArg)), out=resolve(outArg);
await checkOutputBoundary(root,out);
const git=(...args)=>execFileSync('git',['-C',root,...args],{encoding:'utf8'});
assert.equal(git('rev-parse','HEAD').trim(),EXPECTED_HEAD,'reference HEAD changed');
assert.equal(git('status','--porcelain','--untracked-files=no').trim(),'','reference tracked files must be clean');
const tracked=git('ls-files','-z').split('\0').filter(Boolean).sort();
const sha=value=>createHash('sha256').update(value).digest('hex');
const pretty=value=>JSON.stringify(value,null,2)+'\n';
const ts=createRequire(join(root,'package.json'))('typescript');
const protocolRequire=createRequire(join(root,'packages/protocol/package.json'));
const zodPackage=JSON.parse(await readFile(protocolRequire.resolve('zod/package.json'),'utf8'));
const runtime={node:process.version,typescript:ts.version,zod:zodPackage.version,platform:process.platform,arch:process.arch};
const sourceMap=new Map(), astMap=new Map();
async function source(path) {
  if(!sourceMap.has(path))sourceMap.set(path,await readFile(join(root,path),'utf8'));
  return sourceMap.get(path);
}
async function ast(path) {
  if(!astMap.has(path))astMap.set(path,ts.createSourceFile(path,await source(path),ts.ScriptTarget.Latest,true));
  return astMap.get(path);
}
const unwrap=node=>{
 while(ts.isAsExpression(node)||ts.isSatisfiesExpression(node)||ts.isParenthesizedExpression(node))node=node.expression;
 return node;
};
async function findValue(path,name,seen=new Set()) {
 const tag=path+':'+name;assert(!seen.has(tag),'cyclic schema reference '+tag);seen=new Set([...seen,tag]);
 const tree=await ast(path);
 for(const statement of tree.statements) {
  if(ts.isVariableStatement(statement))for(const declaration of statement.declarationList.declarations) {
   if(ts.isIdentifier(declaration.name)&&declaration.name.text===name) {assert(declaration.initializer,tag);return {path,tree,value:unwrap(declaration.initializer),seen};}
  }
  if(ts.isImportDeclaration(statement)&&statement.importClause?.namedBindings&&ts.isNamedImports(statement.importClause.namedBindings)) {
   for(const element of statement.importClause.namedBindings.elements)if(element.name.text===name) {
    const spec=statement.moduleSpecifier.text;assert(spec.startsWith('.'),'nonlocal schema spread '+tag);
    const imported=relative(root,resolve(root,dirname(path),spec.replace(/\.js$/,'.ts'))).split('\\').join('/');
    assert(tracked.includes(imported),'untracked import '+imported);
    return findValue(imported,element.propertyName?.text??element.name.text,seen);
   }
  }
 }
 throw Error('unresolved schema value '+tag);
}
async function flatten(path,name) {
 const found=await findValue(path,name);assert(ts.isObjectLiteralExpression(found.value),'schema table must be an object '+name);
 const result=new Map();
 for(const property of found.value.properties) {
  if(ts.isSpreadAssignment(property)) {
   assert(ts.isIdentifier(property.expression),'unsupported schema spread');
   for(const [key,value] of await flatten(found.path,property.expression.text))result.set(key,value);
  } else {
   assert(ts.isPropertyAssignment(property),'unsupported schema table property');
   const key=property.name;assert(ts.isStringLiteral(key)||ts.isIdentifier(key),'computed schema key');
   result.set(key.text,{file:found.path,line:found.tree.getLineAndCharacterOfPosition(property.getStart(found.tree)).line+1,schema:property.initializer.getText(found.tree)});
  }
 }
 return result;
}

const temp=await mkdtemp(join(tmpdir(),'soda-contract-source-'));
try {
 const modules=tracked.filter(p=>p.startsWith('packages/protocol/src/')&&p.endsWith('.ts')&&!p.endsWith('.test.ts')&&!p.endsWith('.d.ts'));
 await writeFile(join(temp,'package.json'),'{"type":"module"}\n');
 await symlink(join(root,'packages/protocol/node_modules'),join(temp,'node_modules'));
 for(const file of modules) {
  const rel=file.slice('packages/protocol/src/'.length),target=join(temp,rel.replace(/\.ts$/,'.js'));
  await mkdir(dirname(target),{recursive:true});
  const compiled=ts.transpileModule(await source(file),{reportDiagnostics:true,compilerOptions:{module:ts.ModuleKind.ES2022,target:ts.ScriptTarget.ES2022}});
  assert(!compiled.diagnostics?.some(d=>d.category===ts.DiagnosticCategory.Error),'transpile failed '+file);
  await writeFile(target,compiled.outputText);
 }
 const {METHOD_SCHEMAS}=await import(pathToFileURL(join(temp,'messages.js')).href);
 const methods=Object.keys(METHOD_SCHEMAS).sort(), origins=await flatten('packages/protocol/src/messages.ts','METHOD_SCHEMAS');
 assert.deepEqual([...origins.keys()].sort(),methods,'AST and runtime method keys differ');
 assert.equal(methods.length,285,'pinned snapshot method count differs');
 const inputs=[['null',null],['array',[]],['empty',{}],['ids',{workspaceId:'00000000-0000-4000-8000-000000000001',tabId:'00000000-0000-4000-8000-000000000002',paneId:'00000000-0000-4000-8000-000000000003',machineId:'00000000-0000-4000-8000-000000000004',name:'synthetic'}]];
 const cases=[], inventory=[];
 for(const method of methods) {
  const origin=origins.get(method);let blocked=false;
  for(const [kind,params] of inputs) {
   let expected;
   try {
    const result=METHOD_SCHEMAS[method].safeParse(structuredClone(params));
    expected=result.success?{success:true,data:result.data}:{success:false,issues:result.error.issues.map(({code,path,message})=>({code,path,message}))};
   } catch {blocked=true;expected={blocked:true,reason:'schema validation threw'};}
   cases.push({schemaVersion:1,sourceCommit:EXPECTED_HEAD,sourceFileSha256:sha(await source(origin.file)),oracleRuntime:runtime,caseId:`rpc:${method}:${kind}`,request:{method,params},expected,normalization:[],limitations:['params validation only; no service response, event ordering, authorization or side effects captured']});
  }
  inventory.push({id:`rpc:${method}`,transport:'ws-json',method_or_path:method,source:origin,request_fixture:'rpc-params.ndjson#rpc:'+method,response_fixture:null,error_fixtures:[],events:null,auth_scope:null,owner:null,os:null,stage:null,status:blocked?'blocked':'captured',coverage:{params_validation:blocked?'blocked':'captured',response:'unmapped',events:'unmapped',auth_scope:'unmapped'}});
 }
 const discovered=await collectEntries({tracked,source,ast,findValue,ts,sha,localRoot:resolve(dirname(fileURLToPath(import.meta.url)),'../..')});
 inventory.push(...discovered.rows);inventory.sort((a,b)=>a.id<b.id?-1:a.id>b.id?1:0);
 const manifest={schemaVersion:1,sourceCommit:EXPECTED_HEAD,oracleRuntime:runtime,modules:modules.length,wsMethods:methods.length,paramsCases:cases.length,inputs:Object.fromEntries(inputs),entryCounts:Object.fromEntries([...new Set(inventory.map(r=>r.transport))].sort().map(kind=>[kind,inventory.filter(r=>r.transport===kind).length])),localEvidence:discovered.localEvidence,sources:[...sourceMap].sort(([a],[b])=>a<b?-1:a>b?1:0).map(([path,text])=>({path,sha256:sha(text)})),limitations:['HTTP/CLI help and type entries, static filename candidates and documentation pages are discovery entries only. Dynamic paths/delegated commands/helper services require follow-up.','No service routing or response/auth/event contract is verified.','Source TS is type-erased in a temporary directory; reference dist equivalence is not assumed.']};
 const outputs={
  'manifest.json':pretty(manifest),
  'inventory.json':pretty(inventory),
  'rpc-params.ndjson':cases.map(c=>JSON.stringify(c)).join('\n')+'\n',
  'README.md':`# 契約準備の索引\n\n原典HEAD: ${EXPECTED_HEAD}\n\nWS schema keys: ${methods.length}、合成params cases: ${cases.length}。全入口: ${inventory.length}件。\n\nparams validationだけcaptured。serviceの応答/権限/イベントはunmappedで、Rust移植/製品機能の完了を示さない。manifestが出所と制限、inventoryが追跡対象、rpc-params.ndjsonが合成golden。\n`,
 };
 if(flag==='--check') {
  for(const [name,text] of Object.entries(outputs))assert.equal(await readFile(join(out,name),'utf8'),text,'regeneration differs: '+name);
 } else {
  await installOutputs(out,outputs);
 }
 console.log(`contracts: ${methods.length} WS methods, ${cases.length} synthetic params cases; ${flag==='--check'?'regeneration matches':'captured'}`);
} finally {await rm(temp,{recursive:true,force:true});}
