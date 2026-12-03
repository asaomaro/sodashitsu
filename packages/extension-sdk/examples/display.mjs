// Current Node SDK display example. Only SDK NDJSON goes to stdout.
import { stdio } from '@sodashitsu/extension-sdk';
const PANEL='sdk-panel',BAND='sdk-band',SCRIPT='sdk-script';
const scriptBody=`<p>Node SDK data: <span id="data">待機中</span></p><label>Script input<input id="input"></label><button onclick="soda.action('ping')">更新を要求</button><script>
window.addEventListener('message',event=>{const value=event.data;document.getElementById('data').textContent=String(value.count)+' / '+String(value.max)+' / '+typeof value.max;});
soda.action('script-ready');
</script>`;
const log=value=>console.error(JSON.stringify(value));
let session;
try{
 session=await stdio();const scriptAllowed=session.hello.allow.includes('script-html');
 let pane=null,count=0,scriptTarget=null;
 const first=panes=>{if(!Array.isArray(panes))throw Error('invalid pane result');if(!panes.length)return null;if(typeof panes[0].id!=='string')throw Error('missing pane id');return panes[0].id;};
 const refresh=async(scriptDisabled=false)=>{
  const content=`<p>Node SDK count ${count}</p><button data-soda-action="increment">増やす</button><button data-soda-action="script">スクリプトを開く</button><button data-soda-action="close">すべて閉じる</button>`+(scriptDisabled?'<p>スクリプト表示は許可されていません</p>':'');
  await session.call('display.set',{paneId:pane,name:PANEL,kind:'panel',dock:'left',format:'html',title:'Node SDK status',content});
  await session.call('display.set',{paneId:pane,name:BAND,kind:'band',edge:'bottom',format:'text',title:'Node SDK progress',size:32,content:`Node SDK: ${count}`});
 };
 const send=async()=>{
  // The SDK encodes BigInt as an exact standard JSON integer.
  const result=await session.call('display.send',{paneId:pane,name:SCRIPT,data:{count,max:18446744073709551615n}});
  log({event:'display-send',queued:result.queued}); // Handoff, not author execution.
 };
 pane=first(await session.call('ext.panes'));if(pane)await refresh();
 log({event:'display-example-ready',kind:'node-sdk'});
 for(;;){
  const event=await session.nextEvent();if(!event)break;const value=event.value;
  if(event.type==='ext.panes'){
   if(!value.panes.some(value=>value.id===pane)){pane=first(value.panes);count=0;scriptTarget=null;if(pane)await refresh();}continue;
  }
  if(event.type==='display.closed'){if(value.name===SCRIPT&&scriptTarget&&value.displayId===scriptTarget.id&&value.version===scriptTarget.version)scriptTarget=null;continue;}
  if(event.type!=='display.action'||value.paneId!==pane)continue;
  if(value.name===PANEL&&value.action==='increment'||value.name===SCRIPT&&value.action==='ping'){
   if(count>=Number.MAX_SAFE_INTEGER)throw Error('counter limit');count++;await refresh();if(scriptTarget)await send();
  }else if(value.name===PANEL&&value.action==='script'){
   const features=await session.call('display.features');
   if(scriptAllowed&&features.scriptEnabled===true){const result=await session.call('display.set',{paneId:pane,name:SCRIPT,kind:'panel',dock:'right',format:'script-html',title:'Node SDK script',content:scriptBody});scriptTarget={id:result.display.id,version:result.display.version};}
   else {await refresh(true);log({event:'display-script-not-enabled'});}
  }else if(value.name===SCRIPT&&value.action==='script-ready'){if(scriptTarget)await send();}
  else if(value.name===PANEL&&value.action==='close'){await session.call('display.close',{paneId:pane,all:true});scriptTarget=null;}
 }
 await session.closed();
}catch{console.error('Node SDK display example failed');process.exitCode=1;}
finally{if(session)await session.close().catch(()=>{process.exitCode=1;});}
