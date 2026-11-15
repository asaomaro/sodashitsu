<script setup lang="ts">
import { computed,nextTick,onBeforeUnmount,ref,shallowRef,watch } from 'vue';
import { Client,OperationError,type Phase } from '../client';
import { parseJSON,ProtocolError,type UUID,type Workspace } from '../protocol';
import { matchesRegistration,registrationEdit,registrationId,registrationTerminal,sameRegistrationTarget,
 type RegistrationEdit,type RegistrationRecord,type RegistrationSource,type RegistrationTarget } from '../registrations';
const props=defineProps<{client:Client;phase:Phase;open:boolean;workspaces:Pick<Workspace,'id'|'label'|'cwd'>[]}>();
const emit=defineEmits<{close:[]}>();
type ReadySource=Extract<RegistrationSource,{status:'ready'}>;
interface Confirmation {source:ReadySource;edit:RegistrationEdit;original:string|null;returnStage:'list'|'edit';action:string}
interface Observed {
 id:UUID;target:RegistrationTarget;version:string;edit:Pick<RegistrationEdit,'kind'|'id'>;root:string|null;path:string;raw:string|null;
 record:RegistrationRecord|null;sendError:string;lookupError:string;sending:boolean;settled:boolean;
 auto:number;manualOnly:boolean;knownRejected:boolean;
}
const dialog=ref<HTMLDialogElement>(),heading=ref<HTMLElement>(),textarea=ref<HTMLTextAreaElement>(),confirmButton=ref<HTMLButtonElement>();
const selection=ref('user'),source=shallowRef<RegistrationSource|null>(null),stage=ref<'list'|'edit'|'confirm'>('list');
const draftKind=ref<'add'|'replace'|null>(null),draftId=ref(''),raw=ref(''),confirmation=shallowRef<Confirmation|null>(null);
const observed=shallowRef<Observed|null>(null),loading=ref(false),message=ref('');
const ready=computed(()=>props.phase==='ready'),current=computed(()=>source.value?.status==='ready'?source.value:null);
const selectedWorkspace=computed(()=>props.workspaces.find(w=>w.id===selection.value));
const available=computed(()=>selection.value==='user'||!!selectedWorkspace.value);
const busy=computed(()=>!!observed.value&&(observed.value.sending||!observed.value.knownRejected&&!observed.value.manualOnly&&(!observed.value.record||!registrationTerminal(observed.value.record))));
const canEdit=computed(()=>ready.value&&available.value&&!!current.value&&!observed.value&&!loading.value);
let generation=0,cancelRead:(()=>void)|null=null,timer:ReturnType<typeof setTimeout>|null=null,disposed=false,opener:HTMLElement|null=null,lastAction='';
const errors:Record<string,string>={conflict:'現在の登録が変わりました。読み直してから新しい内容を確認してください。',configuration_changed:'現在の登録が変わりました。読み直してから新しい内容を確認してください。',not_found:'対象または結果が見つかりません。結果は最大32件・確定後5分で、再起動でも消えます。未実行の証明ではありません。',unavailable:'接続できません。',busy:'別の処理が進行中です。変更は再送しません。',unauthorized:'認証または画面接続が失効しました。',forbidden:'この接続元は許可されていません。',invalid_input:'JSONの項目・パス・scope等を確認してください。',observation_limit:'入力または応答が上限を超えています。',outcome_unknown:'保存結果は不明です。操作IDで結果だけを確認し、変更は再送しません。'};
function errorText(error:unknown){return error instanceof OperationError?(errors[error.code]??`処理を完了できません（${error.code}）。`):'応答または入力を検証できませんでした。変更は再送していません。';}
function target():RegistrationTarget{return selection.value==='user'?{scope:'user'}:{scope:'project',workspace_id:selection.value};}
function binding(){return selection.value==='user'?'user':`${selection.value}:${selectedWorkspace.value?.cwd??'missing'}`;}
function usable(element:HTMLElement|null):element is HTMLElement{return !!element?.isConnected&&!!element.getClientRects().length&&!element.matches(':disabled');}
function stopRead(){generation++;cancelRead?.();cancelRead=null;if(timer)clearTimeout(timer);timer=null;loading.value=false;}
function still(g:number){return !disposed&&props.open&&ready.value&&generation===g;}
function clearDraft(){draftKind.value=null;draftId.value='';raw.value='';confirmation.value=null;stage.value='list';}
function update(id:UUID,patch:Partial<Observed>){if(!disposed&&props.phase!=='auth_required'&&observed.value?.id===id)observed.value={...observed.value,...patch};}
async function focusAction(action:string,g=generation){
 await nextTick();if(disposed||!props.open||generation!==g)return;
 const element=[...dialog.value!.querySelectorAll<HTMLElement>('[data-registration-action]')].find(e=>e.dataset.registrationAction===action);
 if(usable(element??null))element!.focus();else heading.value?.focus();
}
async function focusRemoved(owner:HTMLElement|null,g=generation){
 await nextTick();if(!disposed&&props.open&&generation===g&&owner&&!usable(owner)&&document.activeElement===document.body)heading.value?.focus();
}
async function readSource(){
 if(!props.open||!ready.value||observed.value||loading.value)return;
 const owner=document.activeElement as HTMLElement|null;
 stopRead();clearDraft();source.value=null;message.value='';
 if(!available.value){message.value='選択したワークスペースがなくなりました。別の保存先を明示的に選んでください。';return;}
 const g=generation,selected=target(),stamp=binding();let cancel!:()=>void;const cancelled=new Promise<void>(resolve=>{cancel=resolve;});cancelRead=cancel;loading.value=true;
 void focusRemoved(owner,g);
 try{
  const value=await props.client.registrationSource(selected,cancelled);
  if(still(g)){if(binding()===stamp)source.value=value;else message.value='保存先が変わりました。現在の登録を読み直してください。';}
 }catch(error){if(still(g))message.value=errorText(error);}
 finally{cancel();if(cancelRead===cancel)cancelRead=null;if(still(g))loading.value=false;}
}
function selectTarget(){stopRead();clearDraft();source.value=null;void readSource();}
function invalidate(){const owner=document.activeElement as HTMLElement|null;stopRead();source.value=null;confirmation.value=null;if(stage.value==='confirm')stage.value=draftKind.value?'edit':'list';message.value='接続または保存先が変わりました。入力をコピーしてから破棄し、現在の登録を読み直してください。';void focusRemoved(owner);}
function example(kind:'native'|'javascript'){
 return JSON.stringify({id:'new-extension',execution:kind==='native'?{kind,program:'/absolute/my-extension',args:[]}:{kind,script:'/absolute/my-extension.mjs',args:[],node:null},description:null,enabled:false,allow:[],main_view:null,views:[],on_unresponsive:'pass',cwd:null},null,2);
}
async function edit(kind:'add'|'replace',id:string,value:string,action:string){
 if(!canEdit.value)return;lastAction=action;draftKind.value=kind;draftId.value=id;raw.value=value;stage.value='edit';message.value='';const g=generation;
 await nextTick();if(still(g)&&stage.value==='edit')textarea.value?.focus();
}
function add(kind:'native'|'javascript'){void edit('add','',example(kind),`add:${kind}`);}
function editableJSON(entry:Record<string,unknown>){
 const pretty=JSON.stringify(entry,null,2);
 if(new TextEncoder().encode(pretty).length>65536)return JSON.stringify(entry);
 return pretty;
}
function replace(entry:Record<string,unknown>){void edit('replace',entry.id as string,editableJSON(entry),`edit:${entry.id}`);}
function askRemove(entry:Record<string,unknown>){
 if(!canEdit.value||!current.value)return;
 lastAction=`remove:${entry.id}`;confirmation.value={source:current.value,edit:{kind:'remove',id:entry.id as string},original:editableJSON(entry),returnStage:'list',action:lastAction};stage.value='confirm';void focusCancel();
}
async function focusCancel(){const g=generation;await nextTick();if(still(g)&&stage.value==='confirm')dialog.value?.querySelector<HTMLButtonElement>('[data-registration-cancel]')?.focus();}
function ask(){
 if(!canEdit.value||!current.value||!draftKind.value)return;
 try{
  const value=parseJSON(raw.value,65536);if(!value||typeof value!=='object'||Array.isArray(value))throw new ProtocolError();
  const id=draftKind.value==='replace'?draftId.value:registrationId((value as Record<string,unknown>).id);
  const intent=registrationEdit({kind:draftKind.value,id,raw:raw.value});
  confirmation.value={source:current.value,edit:intent,original:null,returnStage:'edit',action:lastAction};stage.value='confirm';message.value='';void focusCancel();
 }catch{message.value='JSONの構文、idの一致、入力64KiB以内を確認してください。登録IDの変更は追加・削除で行います。';}
}
async function back(){
 const confirmationBefore=confirmation.value;
 if(stage.value==='confirm'&&confirmationBefore){confirmation.value=null;stage.value=confirmationBefore.returnStage;message.value='';if(stage.value==='edit'){const g=generation;await nextTick();if(still(g))confirmButton.value?.focus();}else void focusAction(confirmationBefore.action);}
 else{clearDraft();message.value='';void focusAction(lastAction);}
}
async function observe(manual=false){
 const op=observed.value;
 if(!op||!op.settled||op.sending||!props.open||!ready.value||loading.value||op.knownRejected||op.record&&registrationTerminal(op.record))return;
 if(!manual&&(op.manualOnly||op.auto>=30)){if(op.auto>=30)update(op.id,{manualOnly:true,lookupError:'自動照会は累計30回で停止しました。既知の操作IDを手動で再確認できます。'});return;}
 const owner=document.activeElement as HTMLElement|null;stopRead();const g=generation;let cancel!:()=>void;const cancelled=new Promise<void>(resolve=>{cancel=resolve;});cancelRead=cancel;loading.value=true;
 void focusRemoved(owner,g);
 update(op.id,{lookupError:'',auto:op.auto+(manual?0:1),manualOnly:op.manualOnly||manual});
 try{
  const record=await props.client.registrationOperation(op.id,cancelled);
  if(!matchesRegistration(record,op.target,op.version,op.edit))throw new ProtocolError();
  if(still(g)&&observed.value?.id===op.id)update(op.id,{record});
 }catch(error){if(still(g))update(op.id,{lookupError:errorText(error),manualOnly:true});}
 finally{
  cancel();if(cancelRead===cancel)cancelRead=null;
  if(still(g)){
   loading.value=false;const current=observed.value;
   if(current?.id===op.id&&!current.manualOnly&&(!current.record||!registrationTerminal(current.record))){
    if(current.auto>=30)update(op.id,{manualOnly:true,lookupError:'自動照会は累計30回で停止しました。既知の操作IDを手動で再確認できます。'});
    else timer=setTimeout(()=>{timer=null;void observe();},2000);
   }
  }
 }
}
async function submit(){
 const intent=confirmation.value;
 if(!intent||!canEdit.value||source.value!==intent.source||!sameRegistrationTarget(intent.source.target,target()))return;
 const owner=document.activeElement as HTMLElement|null;stopRead();
 const id=crypto.randomUUID();observed.value={id,target:structuredClone(intent.source.target),version:intent.source.version,edit:{kind:intent.edit.kind,id:intent.edit.id},root:intent.source.root,path:intent.source.path,raw:intent.edit.kind==='remove'?intent.original:intent.edit.raw,record:null,sendError:'',lookupError:'',sending:true,settled:false,auto:0,manualOnly:false,knownRejected:false};
 source.value=null;clearDraft();message.value='';void focusRemoved(owner);
 try{const record=await props.client.editRegistration(id,intent.source.target,intent.source.version,intent.edit);update(id,{record});}
 catch(error){update(id,{sendError:errorText(error),knownRejected:error instanceof OperationError&&['invalid_input','unauthorized','forbidden','not_found','conflict','observation_limit','busy'].includes(error.code)});}
 finally{update(id,{sending:false,settled:true});if(!disposed&&props.open&&ready.value)void observe();}
}
function acknowledge(){if(busy.value)return;stopRead();observed.value=null;source.value=null;clearDraft();void readSource();}
function close(){stopRead();clearDraft();source.value=null;message.value='';emit('close');}
function closed(event:Event){if(event.target===dialog.value&&!dialog.value?.open&&props.open)close();}
function keyboard(event:KeyboardEvent){
 if(event.key!=='Tab'||!dialog.value?.open)return;
 const stops=[...dialog.value.querySelectorAll<HTMLElement>('button,input,select,textarea,a[href],[tabindex]')].filter(e=>e.tabIndex>=0&&usable(e)),index=stops.indexOf(document.activeElement as HTMLElement);
 if(!stops.length){event.preventDefault();heading.value?.focus();}
 else if(event.shiftKey&&index<=0){event.preventDefault();stops.at(-1)!.focus();}
 else if(!event.shiftKey&&(index<0||index===stops.length-1)){event.preventDefault();stops[0]!.focus();}
}
watch(()=>selectedWorkspace.value?.cwd,(now,before)=>{if(now!==before&&selection.value!=='user'&&(source.value||draftKind.value||confirmation.value))invalidate();});
watch(()=>[props.open,props.phase] as const,async([open,phase],[wasOpen,previousPhase])=>{
 stopRead();let g=generation;
 if(phase==='auth_required'){source.value=null;clearDraft();observed.value=null;}
 if(!open){clearDraft();source.value=null;dialog.value?.close();if(wasOpen&&phase!=='auth_required'){if(usable(opener))opener.focus();else document.querySelector<HTMLElement>('.app-header button:not(:disabled)')?.focus();}return;}
 if(!wasOpen)opener=document.activeElement as HTMLElement;
 if(wasOpen&&previousPhase==='ready'&&phase!=='ready'){invalidate();g=generation;}
 await nextTick();if(!props.open||disposed||generation!==g)return;
 if(!dialog.value?.open){dialog.value?.showModal();heading.value?.focus();}
 if(!ready.value)return;
 if(observed.value)void observe();else if(!wasOpen&&generation===g)void readSource();
},{flush:'post'});
onBeforeUnmount(()=>{disposed=true;stopRead();dialog.value?.close();source.value=null;clearDraft();observed.value=null;});
</script>
<template>
 <dialog ref="dialog" class="registration-editor extension-manager" aria-labelledby="registration-title" @cancel.prevent="close" @close="closed" @keydown="keyboard">
  <div class="extension-header"><h2 id="registration-title" ref="heading" tabindex="-1">拡張の登録</h2><button type="button" class="quiet" aria-label="拡張の登録を閉じる" @click="close">閉じる</button></div>
  <p v-if="!ready" role="status">接続の復旧を待っています。変更は再送しません。</p>
  <p v-if="message" class="error" role="alert">{{message}}</p>
  <section v-if="observed" class="extension-result" aria-label="登録の保存結果" aria-live="polite">
   <strong>{{observed.edit.kind}} · {{observed.record?.status??(observed.sending?'送信中':observed.knownRejected?'送信拒否':'結果不明')}}</strong>
   <dl><dt>対象</dt><dd>{{observed.target.scope}} · {{observed.edit.id}}</dd><dt>確認したルート</dt><dd>{{observed.root??'ユーザー設定'}}</dd><dt>保存先</dt><dd>{{observed.path}}</dd><dt>確認した版</dt><dd>{{observed.version}}</dd><dt>操作ID</dt><dd data-registration-operation>{{observed.id}}</dd></dl>
   <p v-if="observed.sendError">{{observed.sendError}}</p><p v-if="observed.lookupError" class="error">{{observed.lookupError}}</p>
   <details v-if="observed.raw"><summary>送信した登録内容（コピー用）</summary><pre tabindex="0">{{observed.raw}}</pre></details>
   <template v-if="observed.record"><p>ファイル保存: {{observed.record.effect}} · 変更: {{observed.record.changed===null?'未確定':observed.record.changed?'あり':'なし（同じ内容）'}}</p><p v-if="observed.record.error" class="error">{{observed.record.error}}</p><p v-if="observed.record.cleanup_incomplete" class="error">保存後の回収を確認できていません。</p></template>
   <p v-if="!observed.record||!registrationTerminal(observed.record)">変更は自動再送しません。結果不明や404は未実行の証拠ではありません。</p>
   <p v-if="observed.manualOnly">自動照会は停止しています。</p>
   <button v-if="!observed.knownRejected&&(!observed.record||!registrationTerminal(observed.record))" type="button" class="quiet" :aria-disabled="!ready||loading||observed.sending" @click="observe(true)">結果を再確認</button>
   <button type="button" class="quiet" :disabled="!ready||busy" @click="acknowledge">{{observed.manualOnly&&!observed.record||observed.record&&!registrationTerminal(observed.record)&&observed.manualOnly?'結果不明を了承して現在の登録を読み直す':'現在の登録を読み直す'}}</button>
  </section>
  <div class="registration-content" :aria-busy="loading">
   <label for="registration-scope">保存する範囲</label><select id="registration-scope" v-model="selection" :disabled="!ready||!!observed" @change="selectTarget"><option value="user">ユーザー（プロジェクト共通）</option><option v-for="workspace in workspaces" :key="workspace.id" :value="workspace.id">プロジェクト: {{workspace.label||workspace.cwd}} · {{workspace.id.slice(0,8)}}</option><option v-if="!available" :value="selection">選択したワークスペースはありません</option></select>
   <p v-if="loading" role="status">取得中…</p>
   <dl v-if="source" class="extension-details"><dt>プロジェクトのルート</dt><dd>{{source.root??'ユーザー設定（プロジェクト共通）'}}</dd><dt>保存先</dt><dd>{{source.path}}</dd><dt>状態</dt><dd>{{source.status}}{{source.status==='ready'&&!source.exists?'（未作成）':''}}</dd><dt v-if="source.version">確認した版</dt><dd v-if="source.version">{{source.version}}</dd></dl>
   <p v-if="source&&source.status!=='ready'" class="error" role="alert">{{source.problem}}。現在のファイルを修復・上書きせず、保存を止めています。</p>
   <template v-if="stage==='list'">
    <button v-if="!observed" type="button" class="quiet" :aria-disabled="!ready||loading||!available" @click="readSource">現在の登録を読み直す</button>
    <div class="extension-actions"><button type="button" data-registration-action="add:native" :disabled="!canEdit||(current?.document.extensions.length??16)>=16" @click="add('native')">Rustの登録を追加</button><button type="button" data-registration-action="add:javascript" :disabled="!canEdit||(current?.document.extensions.length??16)>=16" @click="add('javascript')">Node.jsの登録を追加</button></div>
    <p v-if="current&&!current.document.extensions.length">この保存先に拡張は登録されていません。</p>
    <ul class="registration-list"><li v-for="entry in current?.document.extensions??[]" :key="entry.id as string"><strong>{{entry.id}}</strong><button type="button" class="quiet" :data-registration-action="`edit:${entry.id}`" :disabled="!canEdit" @click="replace(entry)">編集 {{entry.id}}</button><button type="button" class="danger quiet" :data-registration-action="`remove:${entry.id}`" :disabled="!canEdit" @click="askRemove(entry)">削除 {{entry.id}}</button></li></ul>
   </template>
   <template v-else-if="stage==='edit'">
    <button type="button" class="quiet" @click="back">一覧へ戻る</button>
    <h3>{{draftKind==='add'?'登録を追加':'登録を編集'}}{{draftId?` · ${draftId}`:''}}</h3>
    <label for="registration-json">登録内容（JSON・全項目）</label><textarea id="registration-json" ref="textarea" v-model="raw" rows="18" maxlength="65536" spellcheck="false" :disabled="!!observed"></textarea>
    <p class="muted">入力は64KiB以内です。省略項目は現在形式の既定値になります。projectではcwdを指定できません。登録IDの変更は追加・削除で行います。</p>
    <p class="muted">閉じると未保存の入力を破棄します。送信した処理の結果は保持します。</p>
    <div class="dialog-actions"><button type="button" class="quiet" :disabled="!ready||!!observed||loading" @click="readSource">入力を破棄して読み直す</button><button ref="confirmButton" type="button" :disabled="!canEdit" @click="ask">確認へ進む</button></div>
   </template>
   <template v-else-if="confirmation">
    <h3>{{confirmation.edit.kind}} · {{confirmation.edit.id}} を保存しますか？</h3>
    <dl class="extension-details"><dt>確認した保存先</dt><dd>{{confirmation.source.path}}</dd><dt>確認したルート</dt><dd>{{confirmation.source.root??'ユーザー設定'}}</dd><dt>確認した版</dt><dd>{{confirmation.source.version}}</dd></dl>
    <p v-if="confirmation.source.target.scope==='user'">有効なユーザー登録は保存後に実行対象になります。</p><p v-else>プロジェクトの新しい内容は自動承認されません。「拡張機能」で別途内容を確認し、承認してください。</p>
    <p v-if="confirmation.edit.kind!=='add'">対象の実行が一時停止する場合があります。ファイル保存に失敗しても停止・再起動が起こることがあります。</p>
    <p>省略項目は現在形式の既定値になります。別プロセスの拡張はOSの隔離環境ではありません。</p>
    <h3>{{confirmation.edit.kind==='remove'?'削除する登録（全項目）':'保存する登録（入力したJSON全体）'}}</h3><pre class="extension-registration" tabindex="0">{{confirmation.edit.kind==='remove'?confirmation.original:confirmation.edit.raw}}</pre>
    <div class="dialog-actions"><button type="button" data-registration-cancel class="quiet" @click="back">取消</button><button type="button" :disabled="!canEdit" @click="submit">確認した登録を保存</button></div>
   </template>
  </div>
 </dialog>
</template>
