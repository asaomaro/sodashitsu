// Current Entry: main display sdk-app, optional current UUID view displays.
import {stdio,appCall} from '@sodashitsu/extension-sdk';
import {uuid} from '../src/wire.mjs';
const MAX=18446744073709551615n;
let session;
const enableNotices=process.argv.includes('--enable-notices');
try {
 session=await stdio();
 const operations=[
  {name:'increment',description:'カウンターを増やす',input_schema:{type:'object',properties:{amount:{type:'integer',minimum:0}},additionalProperties:false}},
  {name:'echo',description:'入力をそのまま返す',input_schema:{type:'object'}}
 ];
 if(enableNotices){
  operations.push({name:'notify',description:'拡張通知を発行する',input_schema:{type:'object'}});
  operations.push({name:'revoke_notice',description:'拡張通知を失効する',input_schema:{type:'object'}});
 }
 const registered=await session.call('app.register',{operations});
 const key=registered?.key,version=registered?.version;
 if(typeof key!=='string'||!uuid(version))throw Error('missing registration');
 let count=0n,faces=[];
 const identities=panes=>{
  if(!Array.isArray(panes)||panes.length>64)throw Error('invalid panes');
  const next=[];
  for(const pane of panes){
   if(!uuid(pane.id)||!Array.isArray(pane.views)||pane.views.length>8)throw Error('invalid pane');
   if(pane.content.kind==='app'&&pane.content.binding.extension_key===key){
    if(!uuid(pane.content.binding.id))throw Error('invalid instance');
    next.push({pane:pane.id,name:'sdk-app',instance:pane.content.binding.id,kind:'panel',current:null});
   }
   for(const view of pane.views){
    if(view.extension_key!==key)continue;
    if(!uuid(view.id))throw Error('invalid view');
    next.push({pane:pane.id,name:view.id.replaceAll('-',''),instance:view.id,kind:['band-top','band-bottom'].includes(view.placement)?'band':'panel',current:null});
   }
  }
  if(next.length>128)throw Error('face budget');
  return next;
 };
 const increment=params=>{
  if(Object.keys(params).some(key=>key!=='amount'))throw Error('unknown input');
  const input=Object.hasOwn(params,'amount')?params.amount:1;
  if(!(typeof input==='bigint'||typeof input==='number'&&Number.isSafeInteger(input)))throw Error('unsigned amount required');
  const amount=BigInt(input);
  if(amount<0n||amount>MAX||count+amount>MAX)throw Error('counter limit');
  count+=amount;
  return {count,max:MAX};
 };
 const refresh=async()=>{
  for(const face of faces){
   const content=face.kind==='band'?`SDK app count ${count}`:`<p>SDK app count ${count}</p><button data-soda-action="increment">増やす</button>`;
   const result=await session.call('display.set',{paneId:face.pane,name:face.name,kind:face.kind,format:face.kind==='band'?'text':'html',title:'SDK app',content});
   face.current={id:result.display.id,version:result.display.version};
  }
 };
 faces=identities(await session.call('ext.panes'));await refresh();
 for(;;){
  const event=await session.nextEvent();if(!event)break;
  if(event.type==='ext.panes'){faces=identities(event.value.panes);await refresh();continue;}
  const call=appCall(event);
  if(call){
   const target=call.target;
   let reply;
   try {
    if(target.run_id!==session.hello.runId||target.extension_key!==key||target.registration_version!==version||!faces.some(face=>face.instance===target.instance_id&&face.pane===target.pane_id))throw Error('stale target');
    const result=call.operation==='increment'?increment(call.params):call.operation==='echo'?call.params:(enableNotices&&call.operation==='notify')?await session.call('notice.publish',call.params):(enableNotices&&call.operation==='revoke_notice')?await session.call('notice.revoke',call.params):(()=>{throw Error('unknown operation');})();
    await refresh();reply={call_id:call.call_id,ok:true,result};
   }catch{reply={call_id:call.call_id,ok:false,error:'operation rejected or display update incomplete'};}
   await session.call('app.result',reply);continue;
  }
  const value=event.value;
  if(event.type==='display.action'&&value.action==='increment'&&faces.some(face=>value.paneId===face.pane&&value.name===face.name&&face.current&&value.displayId===face.current.id&&value.version===face.current.version)){
   increment({});await refresh();
  }
 }
 await session.closed();
}catch{console.error('Node SDK app example failed');process.exitCode=1;}
finally{if(session)await session.close().catch(()=>{process.exitCode=1;});}
