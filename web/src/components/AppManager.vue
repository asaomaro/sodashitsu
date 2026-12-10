<script setup lang="ts">
import {computed,nextTick,onBeforeUnmount,ref,shallowRef,watch} from 'vue';
import type {Phase} from '../client';
import type {AppClient} from '../app-client';
import type {AppOperations,AppOperationView} from '../app-operations';
import {appIntent,appParams,placements,projectDirectory,type AppIntent,type PublicOperations,type ViewTarget,type Placement} from '../apps';
import type {UUID,Workspace,ViewBinding} from '../protocol';
import AppOperationStatus from './AppOperationStatus.vue';
const props=defineProps<{open:boolean;phase:Phase;revision:number;client:{readonly appGeneration:number;appPublicOperations(key:string,instance:UUID,cancelled?:Promise<void>):Promise<PublicOperations>};catalogOwner:AppClient;owner:AppOperations;operations:readonly AppOperationView[];workspace:Workspace|null;tabId:UUID|null;paneId:UUID|null}>();
const emit=defineEmits<{close:[]}>();
const dialog=ref<HTMLDialogElement>(),heading=ref<HTMLElement>();
const project=ref(''),target=ref<ViewTarget>('pane'),placement=ref<Placement>('right'),params=ref('{}'),operationName=ref('');
const message=ref(''),confirmation=shallowRef<{intent:AppIntent;stamp:string;epoch:number;opener:HTMLElement|null}|null>(null),publicList=shallowRef<PublicOperations|null>(null);
const ready=computed(()=>props.phase==='ready'),catalog=computed(()=>{void props.revision;return props.catalogOwner.catalog;}),tab=computed(()=>props.workspace?.tabs.find(t=>t.id===props.tabId));
const stamp=computed(()=>JSON.stringify([props.client.appGeneration,props.workspace?.id,props.workspace?.project_dir,props.tabId,props.paneId,catalog.value]));
const currentOperation=computed(()=>publicList.value?.operations.find(op=>op.name===operationName.value));
let generation=0,disposed=false,opener:HTMLElement|null=null,cancelRead:(()=>void)|null=null,reading=false;
const jobs=new Set<Promise<void>>();
function usable(element:HTMLElement|null):element is HTMLElement{return !!element?.isConnected&&!!element.getClientRects().length&&!element.matches(':disabled');}
async function focusHeading(){const g=generation;await nextTick();if(!disposed&&props.open&&g===generation)heading.value?.focus();}
function stopRead(){generation++;cancelRead?.();cancelRead=null;publicList.value=null;operationName.value='';}
function changed(){const wasConfirm=!!confirmation.value||!!publicList.value;stopRead();confirmation.value=null;message.value='現在の接続または対象が変わりました。選択内容を確認し直してください。';if(wasConfirm)void focusHeading();}
function close(){stopRead();confirmation.value=null;params.value='{}';message.value='';emit('close');}
async function ask(input:AppIntent){
 if(!ready.value||!catalog.value||!props.workspace)return;
 try{const intent=appIntent(input);confirmation.value={intent,stamp:stamp.value,epoch:props.client.appGeneration,opener:document.activeElement as HTMLElement};message.value='';const g=generation;await nextTick();if(!disposed&&props.open&&g===generation&&confirmation.value)dialog.value?.querySelector<HTMLButtonElement>('[data-app-cancel]')?.focus();}
 catch{message.value='入力の形式または上限を確認してください。';}
}
function moveOptions(view:ViewBinding){return catalog.value?.candidates.find(c=>c.selection.extension_key===view.extension_key)?.views.find(v=>v.declaration.id===view.view_id);}
function move(view:ViewBinding,value:string){const candidate=catalog.value?.candidates.find(c=>c.selection.extension_key===view.extension_key),decl=moveOptions(view);if(!candidate||!decl?.available||!decl.declaration.placements.includes(value as Placement))return;config({kind:'move_view',instance_id:view.id,placement:value as Placement,selection:candidate.selection});}
function config(change:Extract<AppIntent,{kind:'config'}>['change']){if(catalog.value)void ask({kind:'config',expected_revision:catalog.value.source_revision,change});}
function setProject(){if(!props.workspace)return;try{config({kind:'set_project',workspace_id:props.workspace.id,project_dir:project.value===''?null:projectDirectory(project.value)});}catch{message.value='プロジェクトには絶対パスを指定してください。';}}
async function back(){const before=confirmation.value;confirmation.value=null;const g=generation;await nextTick();if(disposed||!props.open||g!==generation)return;if(usable(before?.opener??null))before!.opener!.focus();else heading.value?.focus();}
function submit(){
 const current=confirmation.value;
 if(!current)return;
 if(!ready.value||!catalog.value||current.stamp!==stamp.value||current.epoch!==props.client.appGeneration){changed();return;}
 try{props.owner.submit(crypto.randomUUID(),current.intent);confirmation.value=null;publicList.value=null;params.value='{}';message.value='操作を一度送信しました。結果はこの画面を閉じても追跡します。';void focusHeading();}
 catch{message.value='操作を受け付けられませんでした。接続と進行中の操作を確認してください。';}
}
function loadOperations(key:string,instance:UUID){
 if(!ready.value||!props.open||reading||!catalog.value)return;
 stopRead();const g=generation,s=stamp.value,epoch=props.client.appGeneration;reading=true;message.value='公開操作を取得しています。';
 const cancelled=new Promise<void>(resolve=>{cancelRead=resolve;});
 const job=Promise.resolve().then(async()=>{
  try{const result=await props.client.appPublicOperations(key,instance,cancelled);if(disposed||!props.open||g!==generation||s!==stamp.value||epoch!==props.client.appGeneration)return;
   const selected=catalog.value?.instances.find(i=>i.instance_id===instance&&i.extension_key===key);
   if(!selected||!selected.active||result.target.extension_key!==key||result.target.instance_id!==instance||result.target.workspace_id!==selected.workspace_id||result.target.tab_id!==selected.tab_id||result.target.pane_id!==selected.pane_id||result.target.run_id!==selected.run_id)throw Error('target');
   publicList.value=result;operationName.value=result.operations[0]?.name??'';message.value=result.operations.length?'':'公開操作はありません。';
  }catch{if(!disposed&&props.open&&g===generation)message.value='公開操作を確認できませんでした。';}
  finally{jobs.delete(job);reading=false;cancelRead?.();cancelRead=null;}
 });jobs.add(job);
}
function call(){const list=publicList.value;if(!list||!currentOperation.value)return;try{void ask({kind:'call',extension_key:list.target.extension_key,instance_id:list.target.instance_id,operation:currentOperation.value.name,params_json:appParams(params.value)});}catch{message.value='引数は64KiB以内のJSON objectで指定してください。';}}
function keyboard(event:KeyboardEvent){
 if(event.key!=='Tab'||!dialog.value?.open)return;
 const stops=[...dialog.value.querySelectorAll<HTMLElement>('button,input,select,textarea,a[href],[tabindex]')].filter(e=>e.tabIndex>=0&&usable(e)),index=stops.indexOf(document.activeElement as HTMLElement);
 if(!stops.length){event.preventDefault();heading.value?.focus();}else if(event.shiftKey&&index<=0){event.preventDefault();stops.at(-1)!.focus();}else if(!event.shiftKey&&(index<0||index===stops.length-1)){event.preventDefault();stops[0]!.focus();}
}
watch(stamp,()=>{if(props.open&&(confirmation.value||publicList.value||reading))changed();});
watch(()=>[props.open,props.phase] as const,async([open,phase],[wasOpen])=>{
 stopRead();confirmation.value=null;const g=generation;
 if(!open){dialog.value?.close();message.value='';params.value='{}';if(wasOpen&&phase!=='auth_required'){if(usable(opener))opener.focus();else document.querySelector<HTMLElement>('.app-header button:not(:disabled)')?.focus();}return;}
 if(!wasOpen){opener=document.activeElement as HTMLElement;project.value=props.workspace?.project_dir??'';message.value='';}
 await nextTick();if(disposed||!props.open||g!==generation)return;if(!dialog.value?.open)dialog.value?.showModal();heading.value?.focus();
},{flush:'post'});
function closed(event:Event){if(event.target===dialog.value&&!dialog.value?.open&&props.open)close();}
function dispose(){disposed=true;stopRead();dialog.value?.close();return Promise.allSettled([...jobs]).then(()=>{});}
defineExpose({dispose,requestChange:config});onBeforeUnmount(()=>{void dispose();});
</script>
<template><dialog ref="dialog" class="extension-manager app-manager" aria-labelledby="apps-title" @cancel.prevent="close" @close="closed" @keydown="keyboard" @keydown.stop @paste.stop @wheel.stop>
 <div class="extension-header"><h2 id="apps-title" ref="heading" tabindex="-1">アプリ/ビュー</h2><button type="button" class="quiet" @click="close">閉じる</button></div>
 <p v-if="!ready" role="status">接続の復旧を待っています。変更は再送しません。</p>
 <p v-if="message" role="status">{{message}}</p>
 <p>ワークスペース: {{workspace?.label??'未選択'}} · プロジェクト: {{workspace?.project_dir??'未設定'}}</p>
 <template v-if="confirmation">
  <h3>この操作を実行しますか？</h3><pre tabindex="0">{{JSON.stringify(confirmation.intent,null,2)}}</pre>
  <p>現在確認した対象に一度だけ送信します。結果が不明でも自動再送しません。</p>
  <div class="dialog-actions"><button data-app-cancel type="button" @click="back">取消</button><button type="button" :disabled="!ready" @click="submit">確認した操作を実行</button></div>
 </template>
 <template v-else>
  <button type="button" :disabled="!ready||!workspace" @click="catalogOwner.refresh()">候補を更新</button>
  <p v-if="catalogOwner.waiting||catalogOwner.reading">現在の候補を確認しています。</p><p v-if="catalogOwner.problem" role="alert">候補を取得できませんでした。</p>
  <template v-if="catalog&&workspace">
   <form @submit.prevent="setProject"><label>プロジェクトフォルダ（空欄で解除）<input v-model="project" :disabled="!ready" maxlength="4096"></label><button type="submit" :disabled="!ready">プロジェクトの変更を確認</button></form>
   <p v-if="!catalog.candidates.length">現在利用できる候補はありません。拡張機能の登録・実行・承認を確認してください。</p>
   <fieldset><legend>追加ビューの表示先</legend><label><input v-model="target" type="radio" value="pane">ペイン</label><label><input v-model="target" type="radio" value="tab">タブ</label><label for="app-placement">配置</label><select id="app-placement" v-model="placement"><option v-for="p in placements" :key="p" :value="p">{{p}}</option></select></fieldset>
   <section v-for="candidate in catalog.candidates" :key="candidate.selection.extension_key" class="extension-card">
    <h3>{{candidate.extension_id}} · {{candidate.scope}}</h3>
    <template v-if="candidate.main"><button type="button" :disabled="!ready||!candidate.main.available" @click="config({kind:'create',workspace_id:workspace.id,label:candidate.main.declaration.title,selection:candidate.selection})">アプリを開く: {{candidate.main.declaration.title}}</button><p v-if="!candidate.main.available">現在利用できません: {{candidate.main.reason}}</p></template>
    <div v-for="view in candidate.views" :key="view.declaration.id"><button type="button" :disabled="!ready||!tabId||!paneId||!view.available||!view.declaration.targets.includes(target)||!view.declaration.placements.includes(placement)" @click="tabId&&paneId&&config({kind:'add_view',tab_id:tabId,pane_id:paneId,selection:candidate.selection,view_id:view.declaration.id,target,placement})">ビューを追加: {{view.declaration.title}}</button><p v-if="!view.available">現在利用できません: {{view.reason}}</p></div>
   </section>
   <section v-for="view in tab?.views??[]" :key="view.id" class="extension-card"><h3>追加ビュー {{view.view_id}} · {{view.id.slice(0,8)}}</h3><label>移動する配置<select :value="view.placement" :disabled="!ready||!moveOptions(view)?.available" @change="move(view,($event.target as HTMLSelectElement).value)"><option v-for="p in placements" :key="p" :value="p" :disabled="!moveOptions(view)?.declaration.placements.includes(p)">{{p}}</option></select></label><button type="button" :disabled="!ready" @click="config({kind:'remove_view',instance_id:view.id})">ビューを削除 {{view.id.slice(0,8)}}</button></section>
   <section aria-label="公開操作"><h3>公開操作</h3><button v-for="instance in catalog.instances" :key="instance.instance_id" type="button" :disabled="!ready||!instance.active" @click="loadOperations(instance.extension_key,instance.instance_id)">操作を選ぶ {{instance.instance_id.slice(0,8)}}</button>
    <template v-if="publicList"><label>操作<select v-model="operationName"><option v-for="operation in publicList.operations" :key="operation.name" :value="operation.name">{{operation.name}}</option></select></label><p>{{currentOperation?.description}}</p><pre tabindex="0">{{currentOperation?.input_schema_json}}</pre><label>引数（JSON object）<textarea v-model="params" maxlength="65536" rows="5" spellcheck="false" /></label><button type="button" :disabled="!ready||!currentOperation" @click="call">公開操作の実行を確認</button></template>
   </section>
  </template>
 </template>
 <AppOperationStatus v-for="operation in operations" :key="operation.id" :operation="operation" :owner="owner" :disabled="!ready" />
</dialog></template>
<style scoped>
.app-manager input[type=radio]{display:inline-block;width:auto;margin-right:8px}
.app-manager button{white-space:normal;overflow-wrap:anywhere;max-width:100%}
.app-manager textarea{width:100%;max-width:100%;font:inherit;resize:vertical}
.app-manager .dialog-actions{flex-wrap:wrap}
.app-manager fieldset{min-width:0}
</style>
