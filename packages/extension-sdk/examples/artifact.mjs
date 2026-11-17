// Current Entry main display sdk-artifact, or a non-band view; requires_project:true.
import {stdio,appCall,artifactStamp,artifactOpen,artifactClose} from '@sodashitsu/extension-sdk';
import {readFile,stat} from 'node:fs/promises';
import {join} from 'node:path';
import {uuid} from '../src/wire.mjs';
const body=await readFile(new URL('./artifact.html',import.meta.url),'utf8');
let session;
try{
 session=await stdio();
 const registered=await session.call('app.register',{operations:[{name:'status',description:'成果物の表示状態',input_schema:{type:'object',properties:{},additionalProperties:false}}]});
 const key=registered?.key;if(typeof key!=='string')throw Error('registration');
 let face=null,reference=null;
 const select=panes=>{
  if(!Array.isArray(panes)||panes.length>64)throw Error('panes');
  for(const pane of panes){
   if(!uuid(pane.id)||typeof pane.project_dir!=='string'||!pane.project_dir.length)continue;
   if(pane.content.kind==='app'&&pane.content.binding.extension_key===key&&uuid(pane.content.binding.id))return {pane:pane.id,instance:pane.content.binding.id,project:pane.project_dir,name:'sdk-artifact',current:null};
   for(const view of pane.views??[])if(view.extension_key===key&&uuid(view.id)&&!['band-top','band-bottom'].includes(view.placement))return {pane:pane.id,instance:view.id,project:pane.project_dir,name:view.id.replaceAll('-',''),current:null};
  }
  return null;
 };
 const release=async()=>{const old=reference;reference=null;if(!old)return true;try{await artifactClose(session,old);return true;}catch{return false;}};
 const refresh=async panes=>{
  const next=select(panes);
  if(face&&next&&['pane','instance','project','name'].every(k=>face[k]===next[k]))return;
  await release();face=next;
  if(face){const result=await session.call('display.set',{paneId:face.pane,name:face.name,kind:'panel',format:'script-html',title:'成果物',content:body});face.current={id:result.display.id,version:result.display.version};}
 };
 await refresh(await session.call('ext.panes'));
 for(;;){
  const event=await session.nextEvent();if(!event)break;const v=event.value;
  if(event.type==='ext.panes'){await refresh(v.panes);continue;}
  const call=appCall(event);
  if(call){const t=call.target,valid=face&&t.run_id===session.hello.runId&&t.extension_key===key&&t.registration_version===registered.version&&t.pane_id===face.pane&&t.instance_id===face.instance&&call.operation==='status'&&Object.keys(call.params).length===0;
   await session.call('app.result',valid?{call_id:call.call_id,ok:true,result:{open:reference!==null}}:{call_id:call.call_id,ok:false,error:'current target required'});continue;}
  if(!face||v.paneId!==face.pane||v.name!==face.name||v.displayId!==face.current?.id||v.version!==face.current?.version)continue;
  if(event.type==='display.closed'){await release();face=null;continue;}
  if(event.type!=='display.action'||!['open','close'].includes(v.action))continue;
  const {nonce,epoch}=v.data??{};if(typeof nonce!=='string'||!/^[0-9a-f]{32}$/.test(nonce)||typeof epoch!=='string'||!/^[1-9][0-9]{0,15}$/.test(epoch))continue;
  const closed=await release();if(closed&&v.action==='close')continue;
  let data;
  try{
   if(!closed){const error=new Error();error.kind='OutcomeUnknown';throw error;}
   const stamp=artifactStamp(await stat(join(face.project,'report.html'),{bigint:true}));
   reference=await artifactOpen(session,{pane_id:face.pane,instance_id:face.instance,path:'report.html',kind:'html',stamp});
   data={nonce,epoch,status:'opened',path:reference.path};
  }catch(error){data={nonce,epoch,status:error?.kind==='OutcomeUnknown'?'unknown':'error'};}
  // New frame nonce and local epoch discard late results, without focus or reload.
  try{await session.call('display.send',{paneId:face.pane,name:face.name,data});}catch{await release();}
 }
 await release();await session.closed();
}catch{console.error('Node SDK artifact example failed');process.exitCode=1;}
finally{if(session)await session.close().catch(()=>{process.exitCode=1;});}
