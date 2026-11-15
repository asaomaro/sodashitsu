<script setup lang="ts">
import { computed,nextTick,onBeforeUnmount,ref,shallowRef,watch } from 'vue';
import { Client,OperationError,type Phase } from '../client';
import { isTerminal,type Candidate,type Catalog,type Change,type ExtensionLog,type OperationRecord } from '../extensions';
import { ProtocolError,type UUID } from '../protocol';
const props=defineProps<{client:Client;phase:Phase;open:boolean}>();
const emit=defineEmits<{close:[]}>();
const dialog=ref<HTMLDialogElement>(),heading=ref<HTMLElement>();
const catalog=shallowRef<Catalog|null>(null),selected=ref<string|null>(null),candidate=shallowRef<Candidate|null>(null),log=shallowRef<ExtensionLog|null>(null);
const stage=ref<'list'|'detail'|'log'|'confirm'>('list'),message=ref(''),loading=ref(false);
type Action=Change|'reload'|'restart';
interface Confirmation {target:Candidate|null;action:Action}
interface Observed {id:UUID;target:Candidate;change:Change;record:OperationRecord|null;error:string;settled:boolean}
const confirmation=shallowRef<Confirmation|null>(null),observed=shallowRef<Observed|null>(null),sending=ref(false),transient=ref('');
const ready=computed(()=>props.phase==='ready'),busy=computed(()=>sending.value||!!observed.value&&!observed.value.error&&(!observed.value.record||!isTerminal(observed.value.record)));
const changeBlocked=computed(()=>busy.value||!!observed.value?.error);
const selectedRow=computed(()=>catalog.value?.extensions.find(e=>e.key===selected.value));
let generation=0,timer:ReturnType<typeof setTimeout>|null=null,cancelRead:(()=>void)|null=null,opener:HTMLElement|null=null,disposed=false;
const errors:Record<string,string>={busy:'別の処理が進行中です。変更は自動再送しません。',conflict:'登録内容が変わりました。最新の内容を確認し直してください。',not_found:'対象または保存結果が見つかりません。結果の記録は5分・最大32件で、再起動でも消えます。未実行の証明ではありません。',unauthorized:'認証または画面接続が失効しました。',forbidden:'この接続元は許可されていません。',unavailable:'接続できません。',outcome_unknown:'結果不明です。変更は再送せず、既知の操作IDで結果だけを確認します。'};
function errorText(error:unknown):string {return error instanceof OperationError?(errors[error.code]??`処理を完了できません（${error.code}）。`):'応答を検証できませんでした。変更は再送していません。';}
function usable(e:HTMLElement|null):e is HTMLElement{return !!e?.isConnected&&!!e.getClientRects().length&&!e.matches(':disabled');}
function stopRead(){generation++;if(timer)clearTimeout(timer);timer=null;cancelRead?.();cancelRead=null;loading.value=false;}
function still(g:number){return !disposed&&props.open&&ready.value&&generation===g;}
async function focusHeading(g=generation){await nextTick();if(!disposed&&props.open&&g===generation)heading.value?.focus();}
async function focusRemoved(owner:HTMLElement|null,g=generation){
 await nextTick();if(!disposed&&props.open&&g===generation&&owner&&!owner.isConnected&&document.activeElement===document.body)heading.value?.focus();
}
function updateRecord(op:Observed,record:OperationRecord){
 if(record.operation_id!==op.id||record.key!==op.target.key||record.digest!==op.target.digest||JSON.stringify(record.change)!==JSON.stringify(op.change))throw new ProtocolError();
 if(observed.value===op)observed.value={...op,record,error:''};
}
async function cycle(g:number,full=false){
 if(!still(g))return;loading.value=true;
 let cancel!:()=>void;const cancelled=new Promise<void>(resolve=>{cancel=resolve;});cancelRead=cancel;
 try{
  const next=await props.client.extensions(cancelled);if(!still(g))return;catalog.value=next;
  const key=selected.value;
  if(key){
   if(!next.extensions.some(e=>e.key===key)){
    const active=document.activeElement as HTMLElement|null;selected.value=null;candidate.value=null;log.value=null;confirmation.value=null;stage.value='list';message.value='対象の登録がなくなりました。一覧から選び直してください。';
    await nextTick();if(still(g)&&active&&!active.isConnected)void focusHeading(g);
   }else{
    const row=next.extensions.find(e=>e.key===key)!;
    if(candidate.value&&candidate.value.digest!==row.digest){
     const active=document.activeElement as HTMLElement|null;confirmation.value=null;stage.value='detail';message.value='登録内容が変わりました。最新の内容を確認し直してください。';
     candidate.value=null;log.value=null;
     await nextTick();if(still(g)&&active&&!active.isConnected)void focusHeading(g);
    }
    if(full){
     const value=await props.client.extensionCandidate(key,cancelled);if(!still(g)||selected.value!==key)return;candidate.value=value;
    }else if(candidate.value){
     candidate.value={...candidate.value,decision:row.decision,disabled_by_user:row.disabled_by_user,group_writable:row.group_writable};
    }
    if(stage.value==='log'){const lines=await props.client.extensionLog(key,cancelled);if(!still(g)||selected.value!==key)return;log.value=lines;}
   }
  }
  const op=observed.value;
  if(op?.settled&&(!op.record||!isTerminal(op.record))){
   try{const record=await props.client.extensionOperation(op.id,cancelled);if(still(g))updateRecord(op,record);}
   catch(error){if(still(g)&&observed.value===op)observed.value={...op,error:errorText(error)};}
  }
 }catch(error){if(still(g))message.value=errorText(error);}
 finally{cancel();if(cancelRead===cancel)cancelRead=null;if(still(g)){loading.value=false;timer=setTimeout(()=>{timer=null;void cycle(g);},2000);}}
}
function refresh(full=false){stopRead();if(props.open&&ready.value)void cycle(generation,full);}
async function select(key:string){stopRead();selected.value=key;candidate.value=null;log.value=null;confirmation.value=null;stage.value='detail';message.value='';void focusHeading();if(ready.value)void cycle(generation,true);}
async function back(){
 const key=selected.value,action=confirmation.value?.action;
 const returnLabel=action?(action==='reload'?'設定を再読込':actionLabel(action)):null;
 confirmation.value=null;stage.value=stage.value==='confirm'&&key?'detail':'list';
 if(stage.value==='list'){selected.value=null;candidate.value=null;log.value=null;}message.value='';refresh();const g=generation;await nextTick();
 if(!props.open||disposed||g!==generation)return;
 const button=returnLabel?[...dialog.value!.querySelectorAll<HTMLElement>('button')].find(e=>e.textContent?.trim()===returnLabel):stage.value==='list'?[...dialog.value!.querySelectorAll<HTMLElement>('[data-extension-key]')].find(e=>e.dataset.extensionKey===key):null;
 if(usable(button??null))button!.focus();else heading.value?.focus();
}
function ask(action:Action){
 if(!ready.value||changeBlocked.value)return;
 const target=action==='reload'?null:candidate.value;if(action!=='reload'&&!target)return;
 confirmation.value={target:target?structuredClone(target):null,action};stage.value='confirm';message.value='';
 void nextTick().then(()=>{if(props.open&&stage.value==='confirm')dialog.value?.querySelector<HTMLButtonElement>('[data-cancel-confirm]')?.focus();});
}
const actionLabel=(action:Action)=>typeof action==='string'?({reload:'再読込',restart:'再起動'})[action]:action.kind==='enabled'?(action.enabled?'有効にする':'無効にする'):({approve:'承認',deny:'拒否',revoke:'承認・拒否を取り消す'})[action.kind];
async function submit(){
 const intent=confirmation.value;if(!intent||!ready.value||changeBlocked.value)return;
 if(intent.target&&(!candidate.value||candidate.value.key!==intent.target.key||candidate.value.digest!==intent.target.digest)){confirmation.value=null;stage.value='detail';message.value='対象が変わりました。もう一度確認してください。';return;}
 const owner=document.activeElement as HTMLElement|null;
 const action=intent.action;sending.value=true;message.value='';transient.value='';confirmation.value=null;stage.value=intent.target?'detail':'list';void focusRemoved(owner);
 if(typeof action==='string'){
  try{if(action==='reload')await props.client.reloadExtensions();else await props.client.restartExtension(intent.target!.key);if(!disposed)transient.value=`${actionLabel(action)}を完了しました。`;}
  catch(error){if(!disposed)transient.value=`${actionLabel(action)}: ${errorText(error)}`;}
  finally{if(!disposed){sending.value=false;if(props.open)refresh();}}return;
 }
 const op:Observed={id:crypto.randomUUID(),target:intent.target!,change:action,record:null,error:'',settled:false};observed.value=op;
 try{const record=await props.client.changeExtension(op.id,op.target,action);if(!disposed)updateRecord(op,record);}
 catch(error){if(!disposed&&observed.value===op)observed.value={...op,error:errorText(error)};}
 finally{if(!disposed){const current=observed.value;if(current?.id===op.id)observed.value={...current,settled:true};sending.value=false;if(props.open)refresh();}}
}
function clearObserved(){if(!busy.value){const owner=document.activeElement as HTMLElement|null;observed.value=null;transient.value='';confirmation.value=null;refresh();void focusRemoved(owner);}}
function discardConfirmation(){confirmation.value=null;stage.value='list';selected.value=null;candidate.value=null;log.value=null;message.value='';}
function close(){stopRead();discardConfirmation();emit('close');}
function closed(event:Event){if(event.target===dialog.value&&!dialog.value?.open&&props.open)close();}
function keyboard(event:KeyboardEvent){
 if(event.key!=='Tab'||!dialog.value?.open)return;
 const stops=[...dialog.value.querySelectorAll<HTMLElement>('button,input,select,textarea,a[href],[tabindex]')].filter(e=>e.tabIndex>=0&&usable(e));
 const index=stops.indexOf(document.activeElement as HTMLElement);
 if(!stops.length){event.preventDefault();heading.value?.focus();}
 else if(event.shiftKey&&index<=0){event.preventDefault();stops.at(-1)!.focus();}
 else if(!event.shiftKey&&(index<0||index===stops.length-1)){event.preventDefault();stops[0]!.focus();}
}
watch(()=>[props.open,props.phase] as const,async([open,phase],[wasOpen])=>{
 stopRead();const g=generation;
 if(!open){discardConfirmation();dialog.value?.close();if(wasOpen&&phase!=='auth_required'){if(usable(opener))opener.focus();else document.querySelector<HTMLElement>('.app-header button:not(:disabled)')?.focus();}return;}
 if(!wasOpen)opener=document.activeElement as HTMLElement;
 await nextTick();if(!props.open||disposed||generation!==g)return;
 if(!dialog.value?.open){dialog.value?.showModal();await focusHeading(g);}
 if(still(g))void cycle(g);
},{flush:'post'});
onBeforeUnmount(()=>{disposed=true;stopRead();dialog.value?.close();observed.value=null;catalog.value=null;candidate.value=null;log.value=null;});
</script>
<template>
 <dialog ref="dialog" class="extension-manager" aria-labelledby="extensions-title" @cancel.prevent="close" @close="closed" @keydown="keyboard">
  <div class="extension-header"><h2 id="extensions-title" ref="heading" tabindex="-1">拡張機能</h2><button class="quiet" aria-label="拡張機能を閉じる" @click="close">閉じる</button></div>
  <p v-if="!ready" role="status">接続の復旧を待っています。変更は再送しません。</p>
  <p v-if="message" class="error" role="alert">{{message}}</p>
  <p v-if="transient" role="status">{{transient}}</p>
  <section v-if="observed" class="extension-result" aria-label="変更結果" aria-live="polite">
   <strong>{{actionLabel(observed.change)}} · {{observed.record?.status??(sending?'送信中':'結果不明')}}</strong>
   <dl><dt>対象</dt><dd>{{observed.target.key}}</dd><dt>確認したdigest</dt><dd>{{observed.target.digest}}</dd><dt>操作ID</dt><dd>{{observed.id}}</dd></dl>
   <p v-if="observed.error">{{observed.error}}</p>
   <template v-if="observed.record"><p>保存結果: {{observed.record.effect}} · 変更: {{observed.record.changed===null?'未確定':observed.record.changed?'あり':'なし'}}</p><p v-if="observed.record.error" class="error">{{observed.record.error}}</p><p v-if="observed.record.cleanup_incomplete" class="error">保存後の回収を確認できていません。</p></template>
   <button v-if="!busy" class="quiet" @click="clearObserved">{{observed.error?'結果不明のまま新しい確認へ':'結果表示を閉じる'}}</button>
  </section>
  <div class="extension-content" :aria-busy="loading">
   <template v-if="stage==='list'">
    <div class="extension-actions"><button :disabled="!ready||changeBlocked" @click="ask('reload')">設定を再読込</button><button class="quiet" :disabled="!ready" @click="refresh(true)">状態を更新</button><span v-if="loading" role="status">取得中…</span></div>
    <p v-if="catalog&&!catalog.ready">拡張実行基盤を準備しています。</p><p v-if="catalog?.problem" class="error">{{catalog.problem}}</p>
    <ul v-if="catalog?.problems.length" class="extension-problems"><li v-for="(problem,index) in catalog.problems" :key="index">{{problem.scope??'設定'}} · {{problem.path}}: {{problem.message}}</li></ul>
    <p v-if="catalog?.extensions.length===0">拡張機能は登録されていません。</p>
    <ul class="extension-list"><li v-for="item in catalog?.extensions??[]" :key="item.key"><button class="quiet" :data-extension-key="item.key" @click="select(item.key)"><strong>{{item.id}}</strong><span>{{item.scope}} · {{item.decision}} · {{item.state}}</span><small>{{item.key}}</small><small v-if="!item.configured_enabled">登録の設定で無効</small><small v-if="item.disabled_by_user">利用者が無効化</small></button></li></ul>
   </template>
   <template v-else>
    <button v-if="stage!=='confirm'" class="quiet" @click="back">一覧へ戻る</button>
    <button v-if="stage!=='confirm'&&selected" class="quiet" :disabled="!ready" @click="refresh(true)">登録内容を更新</button>
    <template v-if="stage==='confirm'&&confirmation">
     <h3>{{actionLabel(confirmation.action)}}を実行しますか？</h3>
     <p v-if="confirmation.action==='reload'">現在の設定を読み直します。内容が変わった拡張は停止・再起動する場合があります。</p>
     <p v-else-if="confirmation.action==='restart'">対象の現在の実行を停止し、現在の登録内容で起動し直します。</p>
     <p v-else-if="typeof confirmation.action!=='string'&&confirmation.action.kind==='approve'">このプロジェクトとdigestの登録を許可します。別プロセスの拡張はOSの隔離環境ではありません。</p>
     <p v-else>対象の保存済み判断を変更します。無効化・拒否・取り消しは対象の実行を停止し、権限を失効させます。</p>
    </template>
    <template v-if="(stage==='confirm'?confirmation?.target:candidate)">
     <dl class="extension-details"><dt>対象</dt><dd>{{(stage==='confirm'?confirmation?.target:candidate)!.key}}</dd><dt>適用範囲</dt><dd>{{(stage==='confirm'?confirmation?.target:candidate)!.scope}}</dd><dt>プロジェクトのルート</dt><dd>{{(stage==='confirm'?confirmation?.target:candidate)!.root??'ユーザー設定（プロジェクト共通）'}}</dd><dt>digest</dt><dd>{{(stage==='confirm'?confirmation?.target:candidate)!.digest}}</dd></dl>
     <p v-if="(stage==='confirm'?confirmation?.target:candidate)!.group_writable" class="error">この登録はグループにも書き込み可能です。内容と書き込み権限を確認してください。</p>
     <h3>登録内容（全項目）</h3><pre class="extension-registration" tabindex="0">{{JSON.stringify((stage==='confirm'?confirmation?.target:candidate)!.entry,null,2)}}</pre>
    </template>
    <div v-if="stage==='confirm'" class="dialog-actions"><button data-cancel-confirm class="quiet" @click="back">取消</button><button :disabled="!ready||changeBlocked" @click="submit">確認した内容で確定</button></div>
    <template v-else-if="candidate">
     <dl><dt>現在の状態</dt><dd>{{selectedRow?.decision}} · {{selectedRow?.state}}</dd><dt>現在の実行ID</dt><dd>{{selectedRow?.run_id??'なし'}}</dd><dt>失敗回数</dt><dd>{{selectedRow?.failures??0}}</dd><dt>最終終了</dt><dd><pre>{{JSON.stringify(selectedRow?.last_exit??null,null,2)}}</pre></dd></dl>
     <p v-if="candidate.entry.enabled===false">登録自体の設定で無効です。設定ファイルでenabledを変更してください。</p>
     <div class="extension-actions">
      <button :disabled="!ready||changeBlocked||candidate.entry.enabled===false" @click="ask({kind:'enabled',enabled:candidate.disabled_by_user})">{{candidate.disabled_by_user?'有効にする':'無効にする'}}</button>
      <button :disabled="!ready||changeBlocked" @click="ask('restart')">再起動</button>
      <template v-if="candidate.scope==='project'"><button v-if="candidate.decision==='pending'||candidate.decision==='denied'" :disabled="!ready||changeBlocked" @click="ask({kind:'approve'})">承認</button><button v-if="candidate.decision==='pending'||candidate.decision==='denied'" :disabled="!ready||changeBlocked" @click="ask({kind:'deny'})">拒否</button><button :disabled="!ready||changeBlocked" @click="ask({kind:'revoke'})">承認・拒否を取り消す</button></template>
      <button class="quiet" :disabled="!ready" @click="stage=stage==='log'?'detail':'log';refresh()">{{stage==='log'?'ログを閉じる':'ログを見る'}}</button>
     </div>
     <section v-if="stage==='log'" aria-label="拡張のログ"><h3>標準エラー出力</h3><p>保持上限200行・1行4096bytes。破棄した行: {{log?.dropped??0}}</p><pre class="extension-log" tabindex="0">{{log?.lines.join('\n')??'取得中…'}}</pre></section>
    </template>
   </template>
  </div>
 </dialog>
</template>
