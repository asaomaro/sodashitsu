import {readFile,writeFile,mkdtemp} from 'node:fs/promises';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import {createRequire} from 'node:module';
import {createServer} from 'node:net';
import {performance} from 'node:perf_hooks';
const source='/workspaces/sodashitsu-main-live-assistant-agents';
const output=process.argv[2];
const runtime=await mkdtemp(join(tmpdir(),'soda-design-baseline-'));
process.chdir(runtime);
for(const key of Object.keys(process.env))if(/^(SODA_|SODACTL_|BASH_ENV$|ENV$)/.test(key))delete process.env[key];
const require=createRequire(source+'/packages/server/package.json');
const WebSocket=require('ws');
const start=performance.now();
const {composeServer}=await import(source+'/packages/server/dist/composeServer.js');
const port=await new Promise((resolve,reject)=>{const s=createServer();s.on('error',reject);s.listen(0,'127.0.0.1',()=>{const p=s.address().port;s.close(e=>e?reject(e):resolve(p));});});
const server=await composeServer({host:'127.0.0.1',port:String(port),stateDir:join(runtime,'state'),shell:'/bin/sh',origin:[]});
let ws;
try{
 await server.listen();
 const startupMs=performance.now()-start;
 const origin=`http://127.0.0.1:${port}`;
 const res=await fetch(origin+'/api/login',{method:'POST',headers:{'content-type':'application/json',origin},body:JSON.stringify({token:server.freshToken})});
 if(res.status!==204)throw Error(`login:${res.status}`);
 ws=new WebSocket(`ws://127.0.0.1:${port}/ws`,{headers:{origin,cookie:res.headers.get('set-cookie').split(';')[0]}});
 await new Promise((ok,no)=>{ws.once('open',ok);ws.once('error',no);});
 const pending=new Map();let seq=0;
 ws.on('message',(data,binary)=>{if(binary)return;const m=JSON.parse(data.toString());const p=pending.get(m.id);if(p){clearTimeout(p.timer);pending.delete(m.id);m.error?p.no(Error(JSON.stringify(m.error))):p.ok(m.result);}});
 function rpc(method,params){return new Promise((ok,no)=>{const id=String(++seq);const timer=setTimeout(()=>{pending.delete(id);no(Error('timeout:'+method));},5000);pending.set(id,{ok,no,timer});ws.send(JSON.stringify({id,method,params}));});}
 await rpc('client.hello',{protocol:1,kind:'desktop'});
 const created=await rpc('workspace.create',{cwd:runtime,label:'isolated-baseline'});
 await rpc('pane.subscribe',{paneId:created.pane.id,scrollbackLines:200});
 await new Promise(r=>setTimeout(r,5000));
 const cpuStart=process.cpuUsage(),wallStart=performance.now(),samples=[];
 for(let i=0;i<30;i++){
  await new Promise(r=>setTimeout(r,1000));
  const text=await readFile('/proc/self/smaps_rollup','utf8');
  samples.push({atMs:performance.now()-wallStart,pssKiB:Number(/^Pss:\s+(\d+)/m.exec(text)[1]),rssKiB:Number(/^Rss:\s+(\d+)/m.exec(text)[1])});
 }
 const cpu=process.cpuUsage(cpuStart),wallMs=performance.now()-wallStart;
 await writeFile(output,JSON.stringify({scenario:'one idle pane, one websocket, no TUI/browser/extensions; server process only',runtime,node:process.version,pid:process.pid,startupMs,warmupSec:5,sampleSec:30,wallMs,cpuPercent:(cpu.user+cpu.system)/1000/wallMs*100,samples},null,2));
}finally{ws?.close();await server.close();}
