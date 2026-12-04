<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { paneAdd, paneResultLabels, paneSettled, type PaneAdd, type PaneKind, type PaneOptions } from '../graph-pane';
import type { GraphPaneAddResult, GraphPaneOperation } from '../graph-pane-operation';
import type { Workspace, UUID } from '../protocol';
import type { GraphWorkspace, GraphLocation } from '../agent-graph';

const props=defineProps<{
  workspaces:readonly Workspace[]; graph:readonly GraphWorkspace[]; initialWorkspace:UUID|null; initialTab:UUID|null;
  operation:GraphPaneOperation|null;
  options:(workspace:UUID,tab:UUID,current:()=>boolean)=>Promise<PaneOptions>;
  add:(request:PaneAdd,current:()=>boolean)=>Promise<GraphPaneAddResult>;
  refresh:(current:()=>boolean)=>Promise<void>; continue:(current:()=>boolean)=>Promise<void>;
}>();
const emit=defineEmits<{close:[];select:[location:GraphLocation]}>();
const dialog=ref<HTMLDialogElement>(), target=ref<HTMLSelectElement>(), heading=ref<HTMLElement>();
const workspace=ref(props.workspaces.some(w=>w.id===props.initialWorkspace)?props.initialWorkspace:props.workspaces[0]?.id ?? null);
const tabs=computed(()=>props.workspaces.find(w=>w.id===workspace.value)?.tabs ?? []);
const tab=ref(tabs.value.some(t=>t.id===props.initialTab)?props.initialTab:tabs.value[0]?.id ?? null);
const options=ref<PaneOptions|null>(null), kind=ref<PaneKind>('shell'), name=ref(''), agentName=ref(''), supervisor=ref('');
const page=ref<'edit'|'confirm'|'result'>(props.operation?'result':'edit');
const frozen=ref<PaneAdd|null>(null), error=ref(''), loading=ref(false);
const submitting=ref(false);
const composing=ref(false);
let live=true, candidate=0, timer:ReturnType<typeof setTimeout>|undefined;
const current=()=>live;
const supervisors=computed(() => props.graph.flatMap(w => w.tabs.flatMap(t =>
  t.panes.filter(p => p.kind==='terminal').map(p => ({
    id:p.pane_id, label:`${w.label} / ${t.label} / ${p.label || '端末'} (${p.pane_id.slice(0,8)})`,
  })),
)));
const operation=computed(()=>props.operation);
const labels=computed(()=>operation.value?.receipt ? paneResultLabels(operation.value.receipt,operation.value.request.supervisor) : null);
function close():void {if(!composing.value)emit('close');}
function focusHeading():void {void nextTick(()=>{if(live) heading.value?.focus();});}
async function fetchOptions():Promise<void> {
  const generation=++candidate, w=workspace.value, t=tab.value;
  options.value=null; frozen.value=null; kind.value='shell'; agentName.value=''; supervisor.value=''; error.value='';
  if(!w||!t)return;
  loading.value=true;
  const valid=()=>live&&candidate===generation&&workspace.value===w&&tab.value===t;
  try {const result=await props.options(w,t,valid);if(valid())options.value=result;}
  catch {if(valid())error.value='候補を取得できませんでした。';}
  finally {if(valid())loading.value=false;}
}
watch(workspace,()=>{tab.value=tabs.value[0]?.id ?? null;});
watch([workspace,tab],()=>{if(page.value==='edit')void fetchOptions();});
watch(kind,value=>{if(value==='shell')agentName.value='';});
function confirm():void {
  if(!options.value||!workspace.value||!tab.value)return;
  try {const {engines:_,...candidateOptions}=options.value;
    frozen.value=paneAdd({...candidateOptions,workspace_id:workspace.value,tab_id:tab.value,name:name.value,kind:kind.value,agent_name:kind.value==='shell'||agentName.value===''?null:agentName.value,supervisor:supervisor.value||null});
    page.value='confirm';error.value='';focusHeading();
  } catch {error.value='表示名または担当名を確認してください。';}
}
async function submit():Promise<void> {
  if(!frozen.value)return;
  submitting.value=true;page.value='result';focusHeading();
  try {
    const result=await props.add(frozen.value,current);
    if(live&&result==='not_submitted'){page.value='edit';void fetchOptions();error.value='送信できませんでした。候補を取得し直してください。';}
  } finally {if(live)submitting.value=false;}
}
function newAdd():void {page.value='edit';name.value='';agentName.value='';supervisor.value='';void fetchOptions();void nextTick(()=>target.value?.focus());}
function keydown(event:KeyboardEvent):void {
  event.stopPropagation();
  if(event.isComposing||event.keyCode===229||composing.value){if(event.key==='Escape')event.preventDefault();return;}
  if(event.key==='Enter' && (event.target instanceof HTMLInputElement))event.preventDefault();
}
function cancel(event:Event):void {event.preventDefault();close();}
function schedule():void {
  if(timer)clearTimeout(timer);
  const op=props.operation;
  if(live&&page.value==='result'&&op&&!op.busy&&!op.unavailable&&(!op.receipt||!paneSettled(op.receipt))) timer=setTimeout(()=>void props.refresh(current),2000);
}
watch(()=>props.operation, schedule, {deep:true});
onMounted(()=>{dialog.value?.showModal();if(page.value==='edit'){void fetchOptions();target.value?.focus();}else{focusHeading();void props.refresh(current);}});
onBeforeUnmount(()=>{live=false;candidate++;if(timer)clearTimeout(timer);});
</script>
<template>
  <dialog ref="dialog" aria-labelledby="graph-pane-title" @cancel="cancel" @keydown="keydown" @keyup.stop @paste.stop @wheel.stop @pointerdown.stop @compositionstart="composing=true" @compositionend="composing=false">
    <h3 id="graph-pane-title" ref="heading" tabindex="-1">{{ page==='edit'?'ペインを追加':page==='confirm'?'追加内容の確認':'追加の結果' }}</h3>
    <p v-if="error" role="alert">{{error}}</p>
    <template v-if="page==='edit'">
      <label>ワークスペース <select ref="target" v-model="workspace"><option v-for="w in workspaces" :key="w.id" :value="w.id">{{w.label}} ({{w.id.slice(0,8)}})</option></select></label>
      <label>タブ <select v-model="tab"><option v-for="t in tabs" :key="t.id" :value="t.id">{{t.label}} ({{t.id.slice(0,8)}})</option></select></label>
      <label>種類 <select v-model="kind" :disabled="!options"><option value="shell">shell</option><option v-for="engine in options?.engines" :key="engine" :value="engine">{{engine}}</option></select></label>
      <label>ペイン表示名 <input v-model="name" maxlength="1024"></label>
      <label v-if="kind!=='shell'">担当名（空欄は自動。小文字英数字、_、-） <input v-model="agentName" maxlength="32"></label>
      <label>監督役 <select v-model="supervisor"><option value="">なし</option><option v-for="s in supervisors" :key="s.id" :value="s.id">{{s.label}}</option></select></label>
      <p v-if="loading" role="status">候補を取得中</p>
      <button type="button" :disabled="!options||loading" @click="confirm">内容を確認</button>
      <button type="button" @click="close">取消</button>
    </template>
    <template v-else-if="page==='confirm' && frozen">
      <p>対象: {{frozen.workspace_id.slice(0,8)}} / {{frozen.tab_id.slice(0,8)}}</p><p>種類: {{frozen.kind}}</p>
      <p>ペイン表示名: {{frozen.name}}</p><p v-if="frozen.kind!=='shell'">担当名: {{frozen.agent_name ?? '自動'}}</p><p>監督役: {{frozen.supervisor ?? 'なし'}}</p>
      <button type="button" @click="submit">追加する</button><button type="button" @click="page='edit'">戻る</button><button type="button" @click="close">取消</button>
    </template>
    <template v-else>
      <p v-if="(submitting && operation?.request.operation_id!==frozen?.operation_id) || operation?.adding" role="status">追加の送信を待っています。</p>
      <template v-else>
      <p v-if="!operation || operation.busy" role="status">処理中</p>
      <p v-if="operation?.unknown">送信結果は不明です。結果を確認してください。</p><p v-if="operation?.unavailable">結果を照会できません。</p>
      <template v-if="operation?.receipt && labels"><p>ペイン作成: {{labels.creation}}</p><p>起動: {{labels.start}}</p>
        <p v-if="operation.receipt.location?.run_id"><small>OS 起動はモデルが利用可能なことを保証しません。</small></p>
        <p v-if="labels.supervision">監督線: {{labels.supervision}}</p><p v-if="labels.name">担当名: {{labels.name}}</p>
        <p v-if="labels.reason">理由: {{labels.reason}}</p>
        <button v-if="operation.receipt.location" type="button" @click="emit('select',operation.receipt.location)">端末を開く</button>
        <button v-if="paneSettled(operation.receipt) && !operation.unknown && operation.uncertainAttempt===null && ['start_failed','supervision_failed'].includes(operation.receipt.phase)" type="button" :disabled="operation.busy" @click="props.continue(current)">{{operation.receipt.phase==='start_failed'?'起動を続ける':'監督線の設定を続ける'}}</button>
      </template>
      <button v-if="operation" type="button" :disabled="operation.busy" @click="props.refresh(current)">結果を確認</button>
      <button v-if="operation && !operation.busy && (operation.unavailable || operation.receipt && paneSettled(operation.receipt))" type="button" @click="newAdd">新しい追加</button>
      </template>
      <button type="button" @click="close">閉じる</button>
    </template>
  </dialog>
</template>
<style scoped>label { display:block; margin:.5rem 0; } dialog { max-width:min(38rem, 90vw); max-height:85vh; overflow:auto; }</style>
