import test from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const fixture = fileURLToPath(new URL('./fixtures/stdio.mjs', import.meta.url));
const hello = { type:'ext.hello',v:1,runId:'9909396f-0463-4099-82af-95ac6815ec65',extension:{id:'test',scope:'user'},allow:[],onUnresponsive:'pass',methods:['ext.features','ext.panes'],events:['ext.hello','ext.result','ext.error','ext.dropped','ext.panes'],display:{features:[],scriptEnabled:false,limits:{}},limits:{lineBytes:4194304,requestsPerSec:50,inputBytesPerSec:2097152,outQueueLines:512,displays:16,displayBytes:8388608} };
async function run(mode) {
  const directory = await mkdtemp(join(tmpdir(), 'soda-node-stdio-'));
  const env = { HOME:directory }; for (const key of ['PATH','LANG','LC_ALL','TZ']) if(process.env[key]) env[key]=process.env[key];
  const child = spawn(process.execPath,[fixture,mode],{cwd:directory,env,stdio:[mode==='unsupported'?'ignore':'pipe','pipe','pipe']});
  let stderr='', stdout='', pending=''; const events=[];
  const exit=once(child,'exit');
  const send=()=>child.stdin.write(JSON.stringify(hello)+'\n');
  const drain=()=>child.stdout.on('data',bytes=>{stdout+=bytes.toString();});
  child.stderr.on('data', bytes=>{
    stderr+=bytes.toString();pending+=bytes.toString();
    while(pending.includes('\n')){
      const index=pending.indexOf('\n'),line=pending.slice(0,index);pending=pending.slice(index+1);
      try {const event=JSON.parse(line);events.push(event);if(event.event==='retry-ready')send();if(event.event==='incomplete')drain();} catch {}
    }
  });
  if(mode!=='slow')drain();
  if(mode==='broken')child.stdout.destroy();
  try {
    if(!['retry','worker','unsupported'].includes(mode)){send();if(mode==='eof')child.stdin.end();}
    // Keep the parent write end open, except for the explicit EOF case.
    const timeout=setTimeout(()=>child.kill('SIGKILL'),12000);
    let code, signal;try{[code,signal]=await exit;}finally{clearTimeout(timeout);}
    // exit can precede the final stderr data/close event.
    if(!child.stderr.closed)await once(child.stderr,'close');
    assert.equal(signal,null,stderr);assert.equal(code,0,stderr);
    if(mode==='slow'){
      assert(events.some(event=>event.event==='incomplete'),stderr);
      const request=JSON.parse(stdout);assert.equal(request.method,'block');assert.equal(request.params.data.length,2*1024*1024);
    }else assert.equal(stdout,'',stderr);
    const expected=mode==='worker'?'worker-unsupported':mode==='unsupported'?'unsupported':'released';
    assert(events.some(event=>event.event===expected),stderr);
  } finally {
    if(child.exitCode===null&&child.signalCode===null){child.kill('SIGKILL');await exit;}
    child.stdin?.destroy();child.stdout.destroy();child.stderr.destroy();await rm(directory,{recursive:true,force:true});
  }
}
for(const mode of ['close','retry','eof','slow','broken','worker','unsupported']){
  test(`actual process stdio ${mode}`,{timeout:15000,skip:process.platform!=='linux'},()=>run(mode));
}
