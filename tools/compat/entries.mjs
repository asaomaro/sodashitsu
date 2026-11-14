// Entry discovery only: no server/CLI imports and no inferred service semantics.
import {readFile} from 'node:fs/promises';
import {join} from 'node:path';
import assert from 'node:assert/strict';
export async function collectEntries({tracked,source,ast,findValue,ts,sha,localRoot}) {
 const rows=[];
 const entry=(id,transport,name,origin,extra={})=>({id,transport,method_or_path:name,source:origin,request_fixture:null,response_fixture:null,error_fixtures:[],events:null,auth_scope:null,owner:null,os:null,stage:null,status:'unmapped',...extra});
 const anchor=(path,node,tree)=>({file:path,line:tree.getLineAndCharacterOfPosition(node.getStart(tree)).line+1});
 const cliPath='packages/cli/src/cliArgs.ts',cli=await findValue(cliPath,'USAGE_LINES');
 assert(ts.isArrayLiteralExpression(cli.value),'USAGE_LINES must remain an array');
 for(const value of cli.value.elements) {
  assert(ts.isStringLiteral(value),'usage entry must remain a literal');
  rows.push(entry('cli:sodactl:'+sha(value.text).slice(0,16),'cli',value.text,anchor(cliPath,value,cli.tree),{discovery:'help usage literal only; parser/exit behavior not captured'}));
 }
 const sodaPath='packages/server/src/cliArgs.ts',soda=await findValue(sodaPath,'USAGE');assert(ts.isStringLiteral(soda.value));
 rows.push(entry('cli:soda:usage','cli',soda.value.text,anchor(sodaPath,soda.value,soda.tree),{discovery:'usage literal only; parser/delegated subcommands not captured'}));
 const sodaTree=await ast(sodaPath),parsed=sodaTree.statements.find(n=>ts.isInterfaceDeclaration(n)&&n.name.text==='ParsedArgs');assert(parsed,'ParsedArgs missing');
 const command=parsed.members.find(n=>ts.isPropertySignature(n)&&n.name.getText(sodaTree)==='command');assert(command&&ts.isUnionTypeNode(command.type),'command union changed');
 for(const variant of command.type.types) {
  assert(ts.isLiteralTypeNode(variant)&&ts.isStringLiteral(variant.literal));
  rows.push(entry('cli:soda:'+variant.literal.text,'cli','soda command variant: '+variant.literal.text,anchor(sodaPath,variant,sodaTree),{discovery:'ParsedArgs type entry; delegated subcommands not exhaustive'}));
 }
 const httpPath='packages/server/src/http/HttpServer.ts',httpTree=await ast(httpPath);
 const httpClass=httpTree.statements.find(n=>ts.isClassDeclaration(n)&&n.members.some(m=>m.name?.getText(httpTree)==='handle'));
 const handle=httpClass?.members.find(m=>m.name?.getText(httpTree)==='handle');assert(handle?.body,'HTTP handle missing');
 const literalRoutes=['/api/login-settings','/api/login','/api/local-login','/api/logout','/api/session','/ask-view/','/display-view/'];
 const routes=new Map();
 function visitHttp(node) {if(ts.isStringLiteral(node)&&literalRoutes.includes(node.text)&&!routes.has(node.text))routes.set(node.text,anchor(httpPath,node,httpTree));ts.forEachChild(node,visitHttp);}
 visitHttp(handle.body);assert.deepEqual([...routes.keys()].sort(),literalRoutes.toSorted(),'HTTP routes differ; review discovery rules');
 for(const [path,origin] of routes)rows.push(entry('http:'+path,'http',path,origin,{discovery:'handle path literal; HTTP methods/auth/response not captured'}));
 const artifactPath='packages/server/src/http/ArtifactFiles.ts',artifact=await findValue(artifactPath,'ARTIFACT_PREFIX');assert(ts.isStringLiteral(artifact.value));
 rows.push(entry('http:artifact-prefix','http',artifact.value.text+'*',anchor(artifactPath,artifact.value,artifact.tree),{discovery:'short-lived bearer prefix; behavior not captured'}));
 rows.push(entry('http:static-fallback','http','static fallback',anchor(httpPath,handle,httpTree),{discovery:'handleStatic fallback; assets/CSP/auth not captured'}));
 for(const [id,path,transport,name] of [
  ['ws:upgrade','packages/server/src/ws/WsServerWs.ts','ws-upgrade','WebSocket upgrade gates'],
  ['ipc:pane-socket','packages/server/src/panesocket/PaneSocket.ts','local-ipc','pane socket whitelist'],
 ]) {
  assert(tracked.includes(path),'service entry moved '+path);await source(path);
  rows.push(entry(id,transport,name,{file:path,line:1},{discovery:'service entry only; gates/whitelist not captured'}));
 }
 const candidates=new Map();
 for(const file of tracked.filter(p=>p.startsWith('packages/server/src/')&&p.endsWith('.ts')&&!p.endsWith('.test.ts')&&!p.endsWith('.d.ts'))) {
  const tree=await ast(file);
  function visit(node) {
   if(ts.isStringLiteral(node)&&/^[^\r\n\0]*\.(?:json|jsonl|sock|key|pem|lock)$/.test(node.text)&&!node.text.includes('://')) {
    const key=file+'\0'+node.text;
    if(!candidates.has(key))candidates.set(key,{value:node.text,origin:anchor(file,node,tree),occurrences:0});
    candidates.get(key).occurrences++;
   }
   ts.forEachChild(node,visit);
  }
  visit(tree);
 }
 for(const [key,item] of candidates)rows.push(entry('storage-candidate:'+sha(key).slice(0,16),'storage-candidate',item.value,item.origin,{discovery:'static filename candidate, possibly external/read-only/log text; ownership/schema/dynamic paths not inferred',occurrences:item.occurrences}));
 const agentText=await source('AGENTS.md');
 for(const file of tracked.filter(p=>p.startsWith('docs/')&&p.endsWith('.md'))) {
  const text=await source(file),title=/^# +(.+)$/m.exec(text)?.[1]??file;
  rows.push(entry('feature-doc:'+file,'documentation',title,{file,line:1},{discovery:'documentation entry only; implementation/operation coverage not captured',linkedFromAgents:agentText.includes(file)}));
 }
 const evidenceFiles=[
  ['binary-frame','fixtures/binary-frames.json','.aidev/works/20261114-binary-frame-compat/test-result.md'],
  ['extension-lines','fixtures/extension-lines.json','.aidev/works/20261114-extension-line-codec/test-result.md'],
  ['extension-process','fixtures/process/echo.mjs','.aidev/works/20261114-extension-process-transport/test-result.md'],
  ['extension-launch','fixtures/extensions/launch-environment.json','.aidev/works/20261114-extension-launch-preparation/test-result.md'],
  ['extension-flow','fixtures/extensions/flow-control.json','.aidev/works/20261114-extension-flow-control/test-result.md'],
 ];
 const localEvidence=[];
 for(const [id,path,report] of evidenceFiles) {
  const fixture=await readFile(join(localRoot,path)),result=await readFile(join(localRoot,report));
  localEvidence.push({id,path,sha256:sha(fixture),report,reportSha256:sha(result)});
  rows.push(entry('evidence:'+id,'migration-evidence',id,{file:path,line:1},{status:'verified',request_fixture:path,discovery:'only this prior reviewed fixture/smoke scope; not an entire service',evidenceReport:report}));
 }
 return {rows,localEvidence};
}
