// Current entry: main display sdk-task or a non-band view, requires_project:true,
// allow:["agent-start"]. No script-html permission or arbitrary terminal input.
import {readFileSync} from 'node:fs';
import {stdio,appCall,taskKinds,taskPrepare,taskStart,taskStatus,taskCancel} from '@sodashitsu/extension-sdk';
import {uuid} from '../src/wire.mjs';
const template=readFileSync(new URL('task.html',import.meta.url),'utf8');
const methods=['task.kinds','task.prepare','task.start','task.status','task.cancel'];
const names=['claude','codex','muse','agy','copilot'];
const labels={preparing:'指示を準備中',ready:'準備完了。内容を確認して開始してください',queued:'受付済み',creating:'作業ペインを作成中',committed:'起動を確定済み',started:'起動指示済み',failed:'失敗',cancelled:'取消済み',unknown:'結果不明'};
const terminal=s=>['started','failed','cancelled','unknown'].includes(s);
const escape=value=>String(value).replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;').replaceAll('"','&quot;').replaceAll("'",'&#39;');
let session;
try{
 session=await stdio();const supported=methods.every(m=>session.hello.methods.includes(m));
 const registered=await session.call('app.register',{operations:[{name:'status',description:'現在のタスク依頼の表示状態',input_schema:{type:'object',properties:{},additionalProperties:false}}]});
 const key=registered?.key,version=registered?.version;if(typeof key!=='string'||!uuid(version))throw Error('registration');
 let face=null,generation=0,pending=null,next=session.nextEvent();const history=new Map();
 const remember=task=>{if(!task)return;if(history.has(task.task_id))history.delete(task.task_id);history.set(task.task_id,task);while(history.size>8)history.delete(history.keys().next().value);};
 const select=panes=>{
  if(!Array.isArray(panes)||panes.length>64)throw Error('panes');
  for(const p of panes){
   if(!uuid(p.id)||!Array.isArray(p.views)||p.views.length>8)throw Error('pane');
   if(typeof p.project_dir!=='string'||!p.project_dir.length)continue;
   if(p.content.kind==='app'&&p.content.binding.extension_key===key){if(!uuid(p.content.binding.id))throw Error('instance');return {pane:p.id,instance:p.content.binding.id,name:'sdk-task',project:p.project_dir};}
   for(const v of p.views)if(v.extension_key===key&&!['band-top','band-bottom'].includes(v.placement)){if(!uuid(v.id))throw Error('instance');return {pane:p.id,instance:v.id,name:v.id.replaceAll('-',''),project:p.project_dir};}
  }
  return null;
 };
 const adopt=panes=>{
  const selected=select(panes);
  if(face&&selected&&['pane','instance','name','project'].every(k=>face[k]===selected[k]))return false;
  remember(face?.task);generation++;if(!Number.isSafeInteger(generation))throw Error('generation');
  face=selected?{...selected,generation,current:null,kind:'',file:'',task:null,attempted:false,cancelRequested:false,cancelAwaiting:false,unavailable:false,notice:'',kinds:null,kindsAttempted:false}:null;
  return true;
 };
 const current=f=>face===f&&face.generation===f.generation;
 const render=async()=>{
  const f=face;if(!f)return;
  const task=f.task,busy=pending!==null,available=f.kinds?.kinds.some(k=>k.kind===f.kind&&k.available)??false;
  const values={project:escape(f.project),generation:String(f.generation),kind:escape(f.kind||'未選択'),file:escape(f.file),
   message:escape(!supported?'この拡張ではタスク起動を利用できません':busy?'処理中。受付済みの結果を確認しています':f.notice||(f.cancelRequested&&task?.cancel_allowed?(f.cancelAwaiting?'取消要求済みです。開始せず、状態を確認してください':'取消要求済みです。必要なら取消を再要求してください'):(task?labels[task.state]:'種類と指示ファイルを選んで準備してください'))),
   inputDisabled:busy||task||!f.kinds?'disabled':'',startDisabled:busy||!task||task.state!=='ready'||f.attempted||f.cancelRequested||f.unavailable||!available?'disabled':'',
   cancelDisabled:busy||!task?.cancel_allowed||f.cancelAwaiting||f.unavailable?'disabled':'',statusDisabled:busy||!task?'disabled':'',
   newDisabled:busy||!task||!terminal(task.state)&&!f.unavailable?'disabled':'',kindsDisabled:busy||!supported?'disabled':'',
   taskId:escape(task?.task_id??'未受付'),paneId:escape(task?.pane_id??'未作成'),
   save:escape(task?(task.save_effect==='replaced'?'作業ペインは保存済み':task.save_effect==='unknown'?'保存結果は不明':'作業ペインの保存はありません')+(task.cleanup_incomplete?'。一時資源の回収は不完全です':''):''),
   options:'<option value=""'+(!f.kind?' selected':'')+'>選択してください</option>'+names.map(kind=>`<option value="${kind}"${kind===f.kind?' selected':''}${f.kinds?.kinds.some(v=>v.kind===kind&&v.available)?'':' disabled'}>${kind}</option>`).join(''),
   history:[...history.values()].map(t=>`<p><code>${escape(t.task_id)}</code>: ${escape(labels[t.state])}</p>`).join('')};
  const content=template.replaceAll(/\{\{([A-Za-z]+)\}\}/g,(_match,k)=>values[k]);
  f.current=null;
  try{const r=await session.call('display.set',{paneId:f.pane,name:f.name,kind:'panel',format:'html',title:'タスク依頼',content});if(current(f)&&uuid(r?.display?.id)&&uuid(r?.display?.version))f.current=r.display;}catch{if(current(f))f.notice='表示結果を確認できません。受付済みの依頼は作業ペインで確認してください';}
 };
 const begin=async(type)=>{
  const f=face;if(!f||pending||!supported)return;
  const data={pane_id:f.pane,instance_id:f.instance},reference=f.task?{task_id:f.task.task_id}:null;
  if(type==='start'){if(!reference||f.task.state!=='ready'||f.attempted||f.cancelRequested||f.unavailable)return;f.attempted=true;}
  if(type==='cancel'){if(!reference||!f.task.cancel_allowed||f.cancelAwaiting||f.unavailable)return;f.cancelRequested=true;f.cancelAwaiting=true;}
  if(type==='status'&&!reference)return;
  if(type==='kinds')f.kindsAttempted=true;
  const request=type==='prepare'?{...data,kind:f.kind,task_file:f.file}:data;
  pending={face:f,type,promise:null};await render();
  const promise=(type==='kinds'?taskKinds(session,data):type==='prepare'?taskPrepare(session,request):type==='start'?taskStart(session,reference):type==='cancel'?taskCancel(session,reference):taskStatus(session,reference));
  pending.promise=promise.then(value=>({type:'done',value}),error=>({type:'done',error}));
 };
 const drive=async()=>{if(face&&supported&&!pending&&!face.kindsAttempted)await begin('kinds');};
 adopt(await session.call('ext.panes'));await render();await drive();
 for(;;){
  const result=await Promise.race(pending?[next.then(event=>({type:'event',event})),pending.promise]:[next.then(event=>({type:'event',event}))]);
  if(result.type==='done'){
   const job=pending;pending=null;
   if(!result.error){if(job.type==='kinds')job.face.kinds=result.value;else{job.face.task=result.value;job.face.unavailable=false;if(job.type==='status')job.face.cancelAwaiting=false;remember(result.value);}job.face.notice=job.type==='cancel'&&result.value.state!=='cancelled'?'取消を要求しました。確定済みの起動は取り消されません。状態を確認してください':'';}
   else{job.face.notice=job.type==='prepare'?'準備結果を確認できません。起動は要求していません':'結果を確認できません。依頼IDの状態と作業ペインを確認してください';if(job.type!=='kinds'&&job.type!=='prepare')job.face.unavailable=result.error.kind==='Business'&&result.error.service?.code==='task_not_found';}
   if(face)await render();await drive();continue;
  }
  if(!result.event)break;next=session.nextEvent();const event=result.event,v=event.value;
  if(event.type==='ext.panes'){if(adopt(v.panes)){await render();await drive();}continue;}
  const call=appCall(event);
  if(call){const t=call.target;const valid=face&&t.run_id===session.hello.runId&&t.extension_key===key&&t.registration_version===version&&t.instance_id===face.instance&&t.pane_id===face.pane&&call.operation==='status'&&Object.keys(call.params).length===0;await session.call('app.result',valid?{call_id:call.call_id,ok:true,result:{task:face.task,working:pending!==null,retained_task_ids:[...history.keys()]}}:{call_id:call.call_id,ok:false,error:'現在の対象ではありません'});continue;}
  if(event.type!=='display.action'||!face?.current||v.paneId!==face.pane||v.name!==face.name||v.displayId!==face.current.id||v.version!==face.current.version||pending)continue;
  const data=v.data;
  if(v.action==='prepare'){
   if(face.task||!data||Object.keys(data).sort().join(',')!=='generation,kind,task_file'||data.generation!==String(face.generation)||!face.kinds?.kinds.some(k=>k.kind===data.kind&&k.available))continue;
   face.kind=data.kind;face.file=data.task_file;await begin('prepare');continue;
  }
  if(!data||Object.keys(data).join(',')!=='value'||data.value!==String(face.generation))continue;
  if(v.action==='reset'&&!face.task){face.kind='';face.file='';face.notice='';await render();}
  else if(v.action==='new'&&face.task&&(terminal(face.task.state)||face.unavailable)){remember(face.task);face.task=null;face.attempted=false;face.cancelRequested=false;face.cancelAwaiting=false;face.unavailable=false;face.notice='新しい依頼を準備してください。前の依頼は削除されません';await render();}
  else if(['kinds','start','cancel','status'].includes(v.action))await begin(v.action);
 }
 if(pending)await pending.promise;await session.closed();
}catch{console.error('Node SDK task example failed');process.exitCode=1;}
finally{if(session)await session.close().catch(()=>{process.exitCode=1;});}
