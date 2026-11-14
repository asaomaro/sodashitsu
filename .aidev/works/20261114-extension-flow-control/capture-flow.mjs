// Execute original pure classes/methods; no imports or server constructor side effects.
import { readFile, writeFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { createRequire } from 'node:module';
import { resolve,join } from 'node:path';
import { execFileSync } from 'node:child_process';
const root=resolve(process.argv[2]), output=resolve(process.argv[3]);
const ts=createRequire(join(root,'package.json'))('typescript');
const files=['packages/server/src/display/rateLimit.ts','packages/server/src/extensions/ExtensionProcess.ts','packages/protocol/src/extension.ts'];
const texts=await Promise.all(files.map(f=>readFile(join(root,f),'utf8')));
const sha=s=>createHash('sha256').update(s).digest('hex');
const debt=texts[1].slice(texts[1].indexOf('export class DebtBucket'),texts[1].indexOf('\nexport interface ExtProcessDeps'));
const methods=texts[1].slice(texts[1].indexOf('  send(line:'),texts[1].indexOf('  private armStall():'));
const constant=name=>{
 const m=texts[2].match(new RegExp('export const '+name+' = ([0-9 *]+);'));
 if(!m)throw Error(name);return Function('return '+m[1])();
};
const queueWrapper=`const EXTENSION_OUT_QUEUE_MAX_LINES=${constant('EXTENSION_OUT_QUEUE_MAX_LINES')};
const EXTENSION_OUT_QUEUE_MAX_BYTES=${constant('EXTENSION_OUT_QUEUE_MAX_BYTES')};
export class QueueOracle {
 outQ=[]; outBytes=0; dropCount=0; blocked=true; stdinEnded=false; stopped=false; output=[];
 logger={warn(){}};
 child={stdin:{write:(text)=>{this.output.push(text.slice(0,-1));return true;}}};
 get inputOpen(){return !this.stopped;}
 fields(x){return x;}
 stop(){this.stopped=true;}
 armStall(){} disarmStall(){}
 ${methods}
 drain(){this.blocked=false;this.flush();this.blocked=true;}
}`;
const load=async source=>import('data:text/javascript;base64,'+Buffer.from(ts.transpileModule(source,{compilerOptions:{target:ts.ScriptTarget.ES2022,module:ts.ModuleKind.ES2022}}).outputText).toString('base64'));
const {TokenBucket}=await load(texts[0]);const {DebtBucket}=await load(debt);const {QueueOracle}=await load(queueWrapper);
const rates=[];
for(const rate of [{perSec:10,burst:3},{perSec:50,burst:100},{perSec:2097152,burst:8388608},{perSec:262144,burst:1048576}]) {
 for(const kind of ['token','debt']) {
 const bucket=kind==='token'?new TokenBucket(rate):new DebtBucket(rate);
 const ops=[];let now=1000;
 for(let i=0;i<220;i++) {
  now+=i%7===0?100:i%11===0?-50:0;
  const n=[1,rate.burst,rate.burst+1,0,1024,17][i%6];
  if(kind==='token'&&i%13===0) {bucket.refund(n);ops.push({action:'refund',n});}
  else {const result=kind==='token'?bucket.take(now,n):bucket.consume(now,n);ops.push({action:kind==='token'?'take':'consume',now,n,result});}
 }
 rates.push({kind,rate,ops});
 }
}
const scenarios=[
 Array.from({length:600},(_,i)=>({type:'display.closed',n:i})).map(line=>({line,policy:'droppable'})),
 [{line:{type:'ext.hello'},policy:'required'},...Array.from({length:20},(_,i)=>({line:{type:'ext.panes',panes:[i]},policy:'panes'})),{line:{type:'ext.result',id:1},policy:'required'}],
 Array.from({length:513},(_,i)=>({line:{type:'ext.result',id:i},policy:'required'})),
 [...Array.from({length:512},(_,i)=>({line:{type:'display.closed',n:i},policy:'droppable'})),{drain:true},...Array.from({length:600},(_,i)=>({line:{type:'display.closed',n:i+512},policy:'droppable'}))],
];
const queues=scenarios.map(ops=>{const q=new QueueOracle();for(const op of ops){if(op.drain)q.drain();else q.send(op.line,op.policy==='panes'?{coalesce:'ext.panes'}:{droppable:op.policy==='droppable'});}q.drain();return {ops:ops.map(op=>op.drain?op:{text:JSON.stringify(op.line),policy:op.policy}),output:q.output,stopped:q.stopped};});
await writeFile(output,JSON.stringify({head:execFileSync('git',['-C',root,'rev-parse','HEAD'],{encoding:'utf8'}).trim(),sources:files.map((path,i)=>({path,sha256:sha(texts[i])})),extraction:{debtSha256:sha(debt),queueMethodsSha256:sha(methods),queueWrapperSha256:sha(queueWrapper),typescript:ts.version,note:'Token class entire original file. Debt class and send/fits/flush methods copied byte-for-byte; wrapper supplies blocked stdin and no-op stall/log methods. No live code executed.'},rates,queues},null,2)+'\n');
console.log(`${rates.length} rate traces, ${queues.length} queue traces`);
