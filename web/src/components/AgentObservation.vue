<script setup lang="ts">
import {computed,nextTick,onBeforeUnmount,ref,watch} from 'vue';
import type {Phase} from '../client';
import type {AgentClient} from '../agent-client';
import type {AgentKind} from '../agent-observation';
const props=defineProps<{open:boolean;phase:Phase;revision:number;owner:AgentClient}>();
const emit=defineEmits<{close:[]}>();
const dialog=ref<HTMLDialogElement>(),heading=ref<HTMLElement>(),composing=ref(false),message=ref('');
const view=computed(()=>{void props.revision;const o=props.owner;return {context:o.context,snapshot:o.snapshot,problem:o.problem,stale:o.stale,waiting:o.waiting,canRefresh:o.canRefresh,reason:o.reason};});
const kinds: Record<AgentKind,string> = {
 pi:'Pi',claude:'Claude Code',codex:'Codex',gemini:'Gemini CLI',cursor:'Cursor Agent',
 devin:'Devin CLI',agy:'Antigravity CLI',cline:'Cline',opencode:'OpenCode',copilot:'GitHub Copilot CLI',
 kimi:'Kimi Code CLI',kiro:'Kiro CLI',droid:'Droid',amp:'Amp',grok:'Grok CLI',hermes:'Hermes Agent',
 kilo:'Kilo Code CLI',qodercli:'Qoder CLI',qwen:'Qwen Code',letta:'Letta Code',maki:'Maki',muse:'Muse Code',bob:'Bob Shell',
};
const states={idle:'待機と推定',working:'作業中と推定',blocked:'確認待ちと推定',unknown:'不明'};
const evidence={screen_idle:'現在の画面の待機表示',screen_working:'現在の画面の作業表示',screen_blocked:'現在の画面の確認待ち表示',none:'状態を推定できる画面の根拠なし'};
const statuses={observed:'担当を確認しました。',unrecognized:'前面のプログラムを対応するエージェントとして識別できませんでした。',unknown:'担当を確認できませんでした。',not_running:'この実行は停止しています。',stale:'確認結果の期限が切れました。',unsupported:'この環境では担当の観測に対応していません。'};
function date(value:number):string {const d=new Date(value);return Number.isFinite(d.getTime())?d.toLocaleString():'時刻の表示範囲外';}
function iso(value:number):string|undefined {const d=new Date(value);return Number.isFinite(d.getTime())?d.toISOString():undefined;}
const text=computed(()=>{const s=view.value.snapshot,a=s?.agent;return !s?'':[
 `ワークスペース: ${s.workspace_id}`,`ペイン: ${s.pane_id}`,`実行: ${s.run_id}`,statuses[s.status],
 ...(a?[`種類: ${kinds[a.kind]}`,`担当 UUID: ${a.id}`,...(a.name?[`名前: ${a.name}`]:[]),`状態: ${states[a.state]}`,`根拠: ${evidence[a.evidence]}`]:[]),
 `確認時点: ${date(s.observed_at)}`,`サーバの期限: ${date(s.expires_at)}`,
 '確認時点の推定です。現在の状態や操作・入力の許可を保証しません。'
].join('\n');});
function usable(v:HTMLElement|null):v is HTMLElement{return !!v?.isConnected&&!!v.getClientRects().length&&!v.matches(':disabled');}
let opener:HTMLElement|null=null,openedPane:string|null=null,generation=0,disposed=false;
function close(){if(!composing.value)emit('close');}
function refresh(){if(composing.value||!view.value.canRefresh)return;try{message.value='';props.owner.refresh();}catch{message.value='更新できませんでした。接続と対象を確認してください。';}}
function keyboard(event:KeyboardEvent){
 if(event.isComposing||composing.value||event.keyCode===229){if(event.key==='Escape')event.preventDefault();return;}
 if(event.key!=='Tab'||!dialog.value?.open)return;
 const stops=[...dialog.value.querySelectorAll<HTMLElement>('button,textarea,[tabindex]')].filter(e=>e.tabIndex>=0&&usable(e)),i=stops.indexOf(document.activeElement as HTMLElement);
 if(!stops.length){event.preventDefault();heading.value?.focus();}
 else if(event.shiftKey&&i<=0){event.preventDefault();stops.at(-1)!.focus();}
 else if(!event.shiftKey&&(i<0||i===stops.length-1)){event.preventDefault();stops[0]!.focus();}
}
watch(()=>props.open,async(open,wasOpen)=>{
 const current=++generation;message.value='';composing.value=false;
 if(!open){dialog.value?.close();if(wasOpen&&props.phase!=='auth_required'){
   if(openedPane===props.owner.context?.pane&&usable(opener))opener.focus();
   else {const fallback=document.querySelector<HTMLElement>('[data-agent-opener]:not(:disabled),.app-header button:not(:disabled)');if(usable(fallback))fallback.focus();}
  }return;}
 opener=document.activeElement as HTMLElement;openedPane=props.owner.context?.pane??null;
 await nextTick();if(disposed||!props.open||generation!==current)return;dialog.value?.showModal();heading.value?.focus();
},{flush:'post'});
function closed(event:Event){if(event.target===dialog.value&&!dialog.value?.open&&props.open&&!disposed)emit('close');}
onBeforeUnmount(()=>{disposed=true;generation++;dialog.value?.close();});
</script>
<template><dialog ref="dialog" class="extension-manager agent-observation" aria-labelledby="agent-observation-title" @cancel.prevent="close" @close="closed" @keydown="keyboard" @keydown.stop @keyup.stop @compositionstart="composing=true" @compositionend="composing=false" @paste.stop @copy.stop @cut.stop @wheel.stop>
 <div class="extension-header"><h2 id="agent-observation-title" ref="heading" tabindex="-1">担当情報</h2><button type="button" class="quiet" @click="close">閉じる</button></div>
 <p>確認時点の推定です。現在の状態や操作・入力の許可を保証しません。</p>
 <p>ペイン: {{view.context?.pane??'未選択'}} · 実行: {{view.context?.run??'未確認'}}</p>
 <p v-if="view.reason==='not_running'" role="status">端末は停止しています。観測は行いません。</p>
 <p v-else-if="view.reason" role="status">対象の実行状態を確認できません。観測は行いません。</p>
 <p v-if="view.stale" role="status">確認結果が古くなりました。必要なときに更新してください。</p>
 <p v-if="view.waiting" role="status">担当を確認しています。</p>
 <p v-if="view.problem" role="alert">確認できませんでした（{{view.problem}}）。自動では再試行しません。</p>
 <p v-if="message" role="alert">{{message}}</p>
 <button type="button" :aria-disabled="!view.canRefresh" @click="refresh">更新</button>
 <template v-if="view.snapshot"><p role="status">{{statuses[view.snapshot.status]}}</p>
  <p>確認時点: <time :datetime="iso(view.snapshot.observed_at)">{{date(view.snapshot.observed_at)}}</time> · サーバの期限: <time :datetime="iso(view.snapshot.expires_at)">{{date(view.snapshot.expires_at)}}</time>（画面では要求開始から最大5秒で失効）</p>
 </template>
 <label v-show="view.snapshot!==null||view.stale">確認結果<textarea :value="text" readonly rows="12" spellcheck="false" /></label>
</dialog></template>
<style scoped>
.agent-observation{width:min(760px,calc(100vw - 24px));max-height:calc(100dvh - 24px);overflow:auto;overflow-wrap:anywhere}
.agent-observation button[aria-disabled=true]{opacity:.45;cursor:default}
.agent-observation textarea{display:block;width:100%;resize:vertical;background:#1d1f2b;color:#f1f2f5;font:14px/1.5 monospace}
.agent-observation textarea:focus-visible{outline:2px solid #a4ffff;outline-offset:3px}
</style>
