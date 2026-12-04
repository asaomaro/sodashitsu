<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue';
import { OperationError, type Client } from '../client';
import type { SummaryPane } from '../agent-summary';
import { fields, type Note, type Notes, type ReportRef, type Todos } from '../session-tools';
import type { UUID } from '../protocol';
const props=defineProps<{client:Client; pane:SummaryPane; mode:'notes'|'todos'; current:()=>boolean; reconnect:()=>boolean}>();
const emit=defineEmits<{close:[]}>();
const dialog=ref<HTMLDialogElement>(), heading=ref<HTMLElement>();
const source=shallowRef<ReportRef|null>(null), oldSource=shallowRef<ReportRef|null>(null), data=shallowRef<Notes|null>(null), todo=shallowRef<Todos|null>(null);
const selected=ref<UUID|null>(null), title=ref(''), body=ref(''), tags=ref(''), group=ref(''), search=ref(''), groupFilter=ref(''), tagFilter=ref('');
const busy=ref(false), invalid=ref(false), reconciled=ref(false), problem=ref(''), baseline=ref(''), composing=ref(false);
interface Attempt { action:'save'|'delete'; source:ReportRef; noteId:UUID|null; title:string; body:string; tags:string; group:string }
const uncertainAttempt=shallowRef<Attempt|null>(null);
let pendingAttempt:Attempt|null=null;
const draft=()=>JSON.stringify([title.value,body.value,tags.value,group.value]); baseline.value=draft();
const dirty=computed(()=>draft()!==baseline.value);
const groups=computed(()=>[...new Set(data.value?.notes.map(n=>n.group).filter(Boolean)??[])].sort());
const allTags=computed(()=>[...new Set(data.value?.notes.flatMap(n=>n.tags)??[])].sort());
const filtered=computed(()=>(data.value?.notes??[]).filter(n=>(!groupFilter.value||n.group===groupFilter.value)&&(!tagFilter.value||n.tags.includes(tagFilter.value))&&(!search.value||[n.title,n.body,n.group,...n.tags].some(s=>s.toLocaleLowerCase().includes(search.value.toLocaleLowerCase())))).sort((a,b)=>a.group.localeCompare(b.group)||b.updated_at_ms-a.updated_at_ms));
let generation=0, closed=false, mutationSent=false, mutationPending=false, subscription:UUID|undefined, timer:ReturnType<typeof setInterval>|undefined;
let socket=props.client.localManagementConnection();
const live=()=>!closed && props.current() && socket();
function discard(){return !dirty.value||window.confirm('未保存のメモを破棄しますか？');}
function select(n:Note|null, force=false){if(!force&&!discard())return; selected.value=n?.id??null; title.value=n?.title??''; body.value=n?.body??''; tags.value=n?.tags.join(', ')??''; group.value=n?.group??''; baseline.value=draft();}
function close(){if(!busy.value&&discard())emit('close');}
function invalidate(message:string){if(mutationPending&&mutationSent&&pendingAttempt)uncertainAttempt.value=pendingAttempt; generation++; invalid.value=true; reconciled.value=false; busy.value=false; if(source.value)oldSource.value=source.value; source.value=null; data.value=null; todo.value=null; if(!dirty.value)select(null,true); problem.value=mutationPending&&mutationSent ? '保存結果を確認できません。下書きを控えてから再読込してください。' : message;}
watch(()=>props.current(),valid=>{if(!valid&&(!invalid.value||busy.value||source.value))invalidate('接続または対象が変わりました。下書きを控えてください。');},{flush:'sync'});
async function subscribe(){
 if(!live())return; const g=++generation; const id=subscription??crypto.randomUUID(); subscription=id; invalid.value=true; busy.value=false;
 const current=()=>live()&&generation===g&&subscription===id;
 try {const result=await props.client.watchToolsSource(props.pane,id,current); if(!current())return; source.value=result; invalid.value=false;
   if(!result){problem.value='会話の報告がありません。';return;} oldSource.value=result; problem.value=''; await load(true);
 } catch {if(current())problem.value='会話の対象を取得できません。';}
}
function sourceChanged(id:UUID){if(id!==subscription||!live())return; const wasInvalid=invalid.value; invalidate('会話の対象が変わりました。下書きを控えてから再読込してください。'); if(!wasInvalid&&!uncertainAttempt.value&&!dirty.value&&!(mutationPending&&mutationSent))void subscribe();}
defineExpose({sourceChanged});
async function load(force=false){
 const target=source.value; if(!live()||invalid.value||!target||busy.value||(!force&&props.mode==='notes'&&!discard()))return;
 const g=++generation, current=()=>live()&&generation===g&&source.value===target&&!invalid.value; busy.value=true; problem.value='';
 try {if(props.mode==='notes'){const r=await props.client.readSessionNotes(props.pane,target,current); if(current()){data.value=r; select(r.notes.find(n=>n.id===selected.value)??r.notes[0]??null,true);}}else{const r=await props.client.readSessionTodos(props.pane,target,current);if(current())todo.value=r;}}
 catch {if(current())problem.value='取得できません。会話の対象と接続を確認してください。';}finally{if(current())busy.value=false;}
}
async function reload(){
 if(!invalid.value){await load();return;}
 const original=oldSource.value;
 if(!original||!props.reconnect()){problem.value='元のペインと実行を現在の接続で確認できません。照合用の内容を控えてください。';return;}
 socket=props.client.localManagementConnection();
 if(!live()){problem.value='接続が利用できません。再接続後に再読込してください。';return;}
 const g=++generation, id=subscription??crypto.randomUUID(); subscription=id; busy.value=true; reconciled.value=false;
 const current=()=>live()&&generation===g&&subscription===id;
 try {
  const found=await props.client.watchToolsSource(props.pane,id,current);
  if(!current())return;
  if(!found||found.kind!==original.kind||found.session_id!==original.session_id){problem.value='元の会話を確認できません。別の会話には照合や書き込みを行いません。';return;}
  source.value=found;
  if(props.mode==='notes'){const result=await props.client.readSessionNotes(props.pane,found,current);if(!current())return;data.value=result;}
  else {const result=await props.client.readSessionTodos(props.pane,found,current);if(!current())return;todo.value=result;}
  reconciled.value=true; problem.value='現在の内容を読み込みました。照合してから一覧の使用を選んでください。';
 } catch {if(current())problem.value='現在の内容を確認できません。接続と対象を確認してください。';}
 finally {if(current())busy.value=false;}
}
function acceptReconciliation(){
 if(!reconciled.value||!live()||!source.value||!discard())return;
 if(props.mode==='notes')select(data.value?.notes.find(n=>n.id===selected.value)??data.value?.notes[0]??null,true);
 invalid.value=false; reconciled.value=false; problem.value='';
}
async function save(remove=false){
 const target=source.value, d=data.value, note=d?.notes.find(n=>n.id===selected.value); if(!live()||invalid.value||!target||!d||busy.value||remove&&!note)return;
 if(remove&&!window.confirm('このメモを削除しますか？'))return;
 let input; try{input=fields({title:title.value.trim(),body:body.value,group:group.value.trim(),tags:[...new Set(tags.value.split(/[,、]/).map(s=>s.trim()).filter(Boolean))]});}catch{if(!remove){problem.value='入力の長さや内容を確認してください。';return;}}
 const g=++generation,current=()=>live()&&generation===g&&source.value===target&&!invalid.value; busy.value=true;problem.value=''; mutationPending=true;mutationSent=false;pendingAttempt={action:remove?'delete':'save',source:{...target},noteId:note?.id??null,title:title.value,body:body.value,tags:tags.value,group:group.value};
 const sent=()=>{mutationSent=true;};
 try {const previous=note?{id:note.id,revision:note.revision}:undefined; const result=remove?await props.client.deleteSessionNote(props.pane,target,previous!,current,sent):await props.client.saveSessionNote(props.pane,target,input!,previous,current,sent); if(current()){data.value=result;select(remove?result.notes[0]??null:result.notes.find(n=>n.id===('saved_id' in result?result.saved_id:undefined))??null,true);}}
 catch (error) {if(current()){
   const code=error instanceof OperationError?error.code:'';
   if(code==='outcome_unknown'||(!code&&mutationSent)){invalidate('保存結果を確認できません。下書きを控えてから再読込してください。');}
   else if(code==='agent_changed'||code==='agent_not_found'||code==='stale_connection'){mutationPending=false;invalidate('会話の対象または接続が変わりました。下書きを控えてください。');}
   else if(code==='session_note_conflict')problem.value='別の画面でメモが更新されました。下書きを控えてから再読込してください。';
   else if(code==='session_note_limit'||code==='invalid_request')problem.value='メモの内容または件数が上限を超えたか、入力が受け付けられませんでした。';
   else if(code==='capacity'||code==='busy')problem.value='処理が混み合っています。時間をおいて操作してください。';
   else problem.value='保存は受け付けられませんでした。下書きを確認してください。';
 }}
 finally{mutationPending=false;mutationSent=false;pendingAttempt=null;if(current())busy.value=false;}
}
function keyboard(e:KeyboardEvent){if(e.key==='Escape'){e.preventDefault();if(!e.isComposing&&!composing.value&&e.keyCode!==229)close();}else if(e.key==='Tab'){const nodes=[...dialog.value!.querySelectorAll<HTMLElement>('button:not(:disabled), input:not(:disabled), textarea:not(:disabled), select:not(:disabled), [tabindex="0"]')].filter(x=>x.offsetParent!==null); if(nodes.length){const first=nodes[0]!,last=nodes[nodes.length-1]!;if(e.shiftKey&&document.activeElement===first){e.preventDefault();last.focus();}else if(!e.shiftKey&&document.activeElement===last){e.preventDefault();first.focus();}}}else if((e.ctrlKey||e.metaKey)&&e.key==='s'){e.preventDefault();if(props.mode==='notes')void save();}}
onMounted(()=>{dialog.value?.showModal();heading.value?.focus();void subscribe();timer=setInterval(()=>{if(props.mode==='todos')void load(true);},5000);});
onBeforeUnmount(()=>{closed=true;generation++;if(timer)clearInterval(timer);if(subscription&&socket())void props.client.unwatchSummarySource(subscription,socket).catch(()=>{});dialog.value?.close();});
</script>
<template>
<dialog ref="dialog" class="session-tools" :aria-label="mode==='notes'?'セッションのメモ':'エージェントの ToDo'" @cancel.prevent="close" @keydown="keyboard" @keydown.stop @keyup.stop @compositionstart="composing=true" @compositionend="composing=false" @paste.stop @copy.stop @cut.stop>
 <header><h2 ref="heading" tabindex="-1">{{mode==='notes'?'セッションのメモ':'エージェントの ToDo'}}</h2><span v-if="oldSource">{{oldSource.kind}} · {{oldSource.session_id}}</span><button type="button" :disabled="busy" @click="reload">再読込</button><button type="button" aria-label="閉じる" @click="close">×</button></header>
 <p v-if="problem" role="alert">{{problem}}</p>
 <button v-if="reconciled" type="button" @click="acceptReconciliation">現在の一覧を使う</button>
 <section v-if="uncertainAttempt" class="uncertain-attempt" aria-label="結果不明の操作">
  <strong>{{uncertainAttempt.action==='delete'?'削除結果が不明なメモ':'保存結果が不明なメモ'}}</strong>
  <p>対象: {{uncertainAttempt.source.kind}} · {{uncertainAttempt.source.session_id}}<template v-if="uncertainAttempt.noteId"> · {{uncertainAttempt.noteId}}</template></p>
  <p>タイトル: {{uncertainAttempt.title}}</p><p>グループ: {{uncertainAttempt.group}} · タグ: {{uncertainAttempt.tags}}</p>
  <pre>{{uncertainAttempt.body}}</pre><p>再読込した一覧と照合してください。</p>
  <button type="button" @click="uncertainAttempt=null">照合用の内容を閉じる</button>
 </section>
 <div v-if="mode==='notes'" class="notes-layout"><aside aria-label="メモ一覧"><button :disabled="busy||!data||invalid" @click="select(null)">新しいメモ</button><input v-model="search" aria-label="メモを検索" placeholder="タイトル・本文・タグを検索"><select v-model="groupFilter" aria-label="グループで絞り込み"><option value="">すべてのグループ</option><option v-for="g in groups" :key="g">{{g}}</option></select><select v-model="tagFilter" aria-label="タグで絞り込み"><option value="">すべてのタグ</option><option v-for="t in allTags" :key="t">{{t}}</option></select><nav><button v-for="n in filtered" :key="n.id" :aria-pressed="selected===n.id" :disabled="busy||invalid" @click="select(n)"><small>{{n.group}}</small><b>{{n.title}}</b><small>{{n.tags.join(' · ')}}</small></button><p v-if="data&&!filtered.length">メモはありません。</p></nav></aside>
 <form @submit.prevent="save()"><label>タイトル<input v-model="title" required :readonly="invalid" :disabled="busy||(!data&&!dirty)"></label><div class="metadata"><label>グループ<input v-model="group" :readonly="invalid" :disabled="busy||(!data&&!dirty)"></label><label>タグ（カンマ区切り）<input v-model="tags" :readonly="invalid" :disabled="busy||(!data&&!dirty)"></label></div><label class="body">メモ<textarea v-model="body" :readonly="invalid" :disabled="busy||(!data&&!dirty)" /></label><footer><span>{{dirty?'未保存':'保存済み'}}</span><button v-if="selected" type="button" :disabled="busy||invalid||!data" @click="save(true)">削除</button><button :disabled="busy||invalid||!data||!title.trim()">保存</button></footer></form></div>
 <main v-else class="todos"><p>参照専用 · 5秒ごとに更新</p><p v-if="todo?.state==='unavailable'" role="status">ToDo を取得できません（{{todo.reason}}）。</p><p v-if="todo?.partial" role="status">記録の一部のみを参照しています。</p><p v-if="todo?.state==='available'&&!todo.items.length" role="status">このセッションには記録された ToDo がありません。</p><ul><li v-for="item in todo?.items" :key="item.id"><span>{{item.status==='completed'?'✓ 完了':item.status==='in_progress'?'▶ 進行中':'○ 未着手'}}</span> {{item.text}}<p v-if="item.description">{{item.description}}</p></li></ul></main>
</dialog>
</template>
<style scoped>
.session-tools{width:min(1000px,calc(100vw - 24px));height:min(650px,calc(100dvh - 24px));max-width:calc(100vw - 24px);max-height:calc(100dvh - 24px);padding:0;background:var(--soda-menu-bg);color:var(--soda-fg);border:1px solid var(--soda-menu-border);border-radius:8px}.session-tools[open]{display:flex;flex-direction:column}.session-tools::backdrop{background:#0009}header,footer{display:flex;align-items:center;gap:8px;padding:8px}header h2,footer span{flex:1}header span{overflow-wrap:anywhere}button,input,textarea,select{font:inherit;color:inherit;background:var(--soda-input-bg);border:1px solid var(--soda-menu-border);border-radius:4px;padding:6px;box-sizing:border-box}button:disabled{opacity:.5}.notes-layout{display:grid;grid-template-columns:minmax(180px,26%) 1fr;flex:1;min-height:0}aside,form{display:flex;flex-direction:column;gap:8px;padding:10px;min-height:0;min-width:0}aside{border-right:1px solid var(--soda-menu-border)}nav,.todos{overflow:auto}nav button{display:block;text-align:left;width:100%}nav small,nav b{display:block;overflow-wrap:anywhere}form label{display:flex;flex-direction:column;gap:4px}.metadata{display:grid;grid-template-columns:1fr 1fr;gap:8px}.body{flex:1}.body textarea{flex:1;min-height:90px}.todos{padding:12px}.todos li{white-space:pre-wrap;overflow-wrap:anywhere;padding:8px}[role=alert]{padding:8px}.uncertain-attempt{padding:8px;max-height:180px;overflow:auto;border-bottom:1px solid var(--soda-menu-border)}.uncertain-attempt p{margin:4px 0}.uncertain-attempt pre{white-space:pre-wrap;overflow-wrap:anywhere}@media(max-width:600px){.notes-layout{grid-template-columns:1fr;overflow:auto}aside{max-height:200px}form{min-height:350px}.metadata{grid-template-columns:1fr}}
</style>
