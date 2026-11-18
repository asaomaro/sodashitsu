<script setup lang="ts">
import {computed,nextTick,onBeforeUnmount,ref,shallowRef,watch} from 'vue';
import type {Phase} from '../client';
import type {Workspace,UUID} from '../protocol';
import type {WorkClient} from '../work-client';
import {workKind,workResource,type WorkSource,type WorkRule,type WorkSkill} from '../work-inspection';
const props=defineProps<{open:boolean;phase:Phase;revision:number;owner:WorkClient;workspace:Workspace|null;remote?:boolean}>();
const emit=defineEmits<{close:[]}>();
const dialog=ref<HTMLDialogElement>(),heading=ref<HTMLElement>();
const query=ref(''),resource=ref(''),message=ref(''),composing=ref(false);
type Request={kind:'inspect'}|{kind:'read';item:UUID;path:string|null};
const requested=shallowRef<Request|null>(null);
const view=computed(()=>{void props.revision;const owner=props.owner;return {context:owner.context,kind:owner.kind,catalogue:owner.catalogue,item:owner.item,document:owner.document,problem:owner.problem,stale:owner.stale,available:owner.available,canRead:owner.canRead,waiting:owner.waiting};});
const isSkill=computed(()=>!!view.value.item&&!!view.value.catalogue?.skills.some(s=>s.id===view.value.item!.id));
const resourcePath=computed(()=>{try{return workResource(resource.value);}catch{return undefined;}});
const skills=computed(()=>view.value.catalogue?.skills.filter(s=>matches(`${s.name} ${s.description} ${s.path} ${source(s.source)}`))??[]);
const rules=computed(()=>view.value.catalogue?.rules.filter(r=>matches(`${r.path} ${source(r.source)}`))??[]);
const diagnostics:Record<string,string>={limit:'探索または保持の上限',unreadable:'読み取れない項目',unsupported:'参照対象外の形式',invalid_metadata:'不正なメタデータ',invalid_source:'無効な参照元'};
function matches(value:string){return value.toLowerCase().includes(query.value.toLowerCase());}
function source(value:WorkSource):string {return value.role==='project'?(value.ancestor===0?'現在のプロジェクト':`祖先プロジェクト（${value.ancestor}階層上）`):({user:'ユーザー',engine:'エージェント設定',admin:'システム'} as const)[value.role];}
function expiry(value:number):string {const date=new Date(value);return Number.isFinite(date.getTime())?date.toLocaleString():'期限の表示範囲外';}
function usable(value:HTMLElement|null):value is HTMLElement {return !!value?.isConnected&&!!value.getClientRects().length&&!value.matches(':disabled');}
let opener:HTMLElement|null=null,openedWorkspace:UUID|null=null,generation=0,disposed=false;
function attempt(run:()=>void){try{message.value='';run();}catch{message.value='操作できませんでした。接続・対象と資料パスを確認してください。';}}
function blocked(item:UUID,path:string|null):boolean {const request=requested.value;return !view.value.canRead||view.value.waiting&&request?.kind==='read'&&request.item===item&&request.path===path;}
const refreshBlocked=computed(()=>!view.value.available||view.value.waiting&&requested.value?.kind==='inspect');
function refresh(){if(refreshBlocked.value||composing.value)return;requested.value={kind:'inspect'};attempt(()=>props.owner.refresh());}
function selectKind(event:Event){if(!view.value.available||composing.value){(event.target as HTMLSelectElement).value=view.value.kind;return;}attempt(()=>{const kind=workKind((event.target as HTMLSelectElement).value);if(kind===view.value.kind)return;requested.value={kind:'inspect'};query.value='';resource.value='';props.owner.selectKind(kind);});}
function pick(item:WorkRule|WorkSkill){if(blocked(item.id,null)||composing.value)return;requested.value={kind:'read',item:item.id,path:null};resource.value='';attempt(()=>props.owner.read(item.id));}
const resourceBlocked=computed(()=>!isSkill.value||resourcePath.value==null||!view.value.item||blocked(view.value.item.id,resourcePath.value));
function readResource(){if(resourceBlocked.value||composing.value)return;const item=view.value.item!,path=resourcePath.value!;requested.value={kind:'read',item:item.id,path};attempt(()=>props.owner.read(item.id,path));}
function back(){if(composing.value)return;requested.value=null;message.value='';props.owner.back();}
function close(){if(!composing.value)emit('close');}
function keyboard(event:KeyboardEvent){
 if(event.isComposing||composing.value||event.keyCode===229){if(event.key==='Escape')event.preventDefault();return;}
 if(event.key!=='Tab'||!dialog.value?.open)return;
 const stops=[...dialog.value.querySelectorAll<HTMLElement>('button,input,select,textarea,[tabindex]')].filter(e=>e.tabIndex>=0&&usable(e)),index=stops.indexOf(document.activeElement as HTMLElement);
 if(!stops.length){event.preventDefault();heading.value?.focus();}else if(event.shiftKey&&index<=0){event.preventDefault();stops.at(-1)!.focus();}else if(!event.shiftKey&&(index<0||index===stops.length-1)){event.preventDefault();stops[0]!.focus();}
}
watch(()=>props.open,async(open,wasOpen)=>{
 const current=++generation;message.value='';composing.value=false;
 if(!open){dialog.value?.close();if(wasOpen&&props.phase!=='auth_required'){
   if(openedWorkspace===props.workspace?.id&&usable(opener))opener.focus();
   else {const fallback=document.querySelector<HTMLElement>('[data-work-opener]:not(:disabled),.app-header button:not(:disabled)');if(usable(fallback))fallback.focus();}
  }return;}
 opener=document.activeElement as HTMLElement;openedWorkspace=props.workspace?.id??null;query.value='';resource.value='';requested.value={kind:'inspect'};
 await nextTick();if(disposed||!props.open||generation!==current)return;dialog.value?.showModal();heading.value?.focus();
},{flush:'post'});
function closed(event:Event){if(event.target===dialog.value&&!dialog.value?.open&&props.open&&!disposed)emit('close');}
onBeforeUnmount(()=>{disposed=true;generation++;dialog.value?.close();});
</script>
<template><dialog ref="dialog" class="extension-manager work-inspection" aria-labelledby="work-inspection-title" @cancel.prevent="close" @close="closed" @keydown="keyboard" @keydown.stop @keyup.stop @compositionstart="composing=true" @compositionend="composing=false" @paste.stop @copy.stop @cut.stop @wheel.stop>
 <div class="extension-header"><h2 id="work-inspection-title" ref="heading" tabindex="-1">規約・スキルの参照</h2><button type="button" class="quiet" @click="close">閉じる</button></div>
 <p>ワークスペース: {{workspace?.label??'未選択'}} · プロジェクト: {{workspace?.project_dir??'未設定'}}</p>
 <p v-if="!workspace?.project_dir">{{remote ? '接続先のワークスペースにプロジェクトフォルダが設定されていません。' : '「アプリ/ビュー」でプロジェクトフォルダを設定してください。端末の作業フォルダからは推測しません。'}}</p>
 <template v-else>
  <p>ここに表示するものは参照候補です。エージェントでの有効化や実行許可を示すものではありません。スクリプトやインポートは実行しません。</p>
  <p v-if="phase!=='ready'" role="status">接続の復旧を待っています。再接続後は一覧を明示的に更新してください。</p>
  <p v-if="view.stale" role="status">接続・対象または期限が変わりました。一覧を更新して選び直してください。</p>
  <p v-if="message" role="alert">{{message}}</p><p v-if="view.problem" role="alert">参照を完了できませんでした（{{view.problem}}）。自動再試行はしません。</p>
  <div class="work-controls"><label for="work-kind">エージェント種別</label><select id="work-kind" :value="view.kind" :aria-disabled="!view.available" @change="selectKind"><option value="codex">Codex</option><option value="claude">Claude</option></select><button type="button" :aria-disabled="refreshBlocked" @click="refresh">一覧を更新</button></div>
  <p v-if="view.waiting" role="status">参照内容を確認しています。</p>
  <template v-if="view.catalogue">
   <p>確認結果の期限: <time :datetime="Number.isFinite(new Date(view.catalogue.expires_at).getTime())?new Date(view.catalogue.expires_at).toISOString():undefined">{{expiry(view.catalogue.expires_at)}}</time></p>
   <div v-if="view.catalogue.partial" role="status">一覧には取得できなかった候補があります。<ul><li v-for="diagnostic in view.catalogue.diagnostics" :key="diagnostic.code">{{diagnostics[diagnostic.code]}}: {{diagnostic.count}}件</li></ul></div>
   <p v-if="view.catalogue.duplicates">同じ実体の重複を{{view.catalogue.duplicates}}件省きました。</p>
   <label>候補を絞り込む<input v-model="query" maxlength="1024" type="search"></label>
   <section aria-label="規約の候補"><h3>規約の候補</h3><ul><li v-for="rule in rules" :key="rule.id"><button type="button" :aria-disabled="blocked(rule.id,null)" @click="pick(rule)">規約: {{rule.path}} · {{source(rule.source)}}</button></li></ul><p v-if="!rules.length">一致する規約候補はありません。</p></section>
   <section aria-label="スキルの候補"><h3>スキルの候補</h3><ul><li v-for="skill in skills" :key="skill.id"><button type="button" :aria-disabled="blocked(skill.id,null)" @click="pick(skill)">スキル: {{skill.name}} · {{source(skill.source)}} · {{skill.path}}</button><p>{{skill.description}}</p><p v-if="skill.name_default||skill.description_default">{{skill.name_default?'名前をフォルダ名から補完。':''}}{{skill.description_default?'説明を本文から補完。':''}}</p><p v-if="skill.nonstandard_name">標準の命名形式に一致しない名前です。</p></li></ul><p v-if="!skills.length">一致するスキル候補はありません。</p></section>
  </template>
  <section v-if="view.item" aria-label="選択した参照資料"><h3>{{'name' in view.item?view.item.name:view.item.path}}</h3><p>出所: {{source(view.item.source)}} · {{view.item.path}}</p><button type="button" @click="back">一覧に戻る</button>
   <form v-if="isSkill" @submit.prevent="readResource"><label>スキル内の相対資料パス<input v-model="resource" maxlength="4096" placeholder="references/example.md"></label><button type="submit" :aria-disabled="resourceBlocked">資料を読む</button></form>
   <template v-if="view.document"><p>表示中: {{view.document.path??view.item.path}} · SHA-256: <code>{{view.document.version}}</code></p><label>参照本文<textarea :value="view.document.text" readonly rows="14" spellcheck="false" /></label></template>
  </section>
 </template>
</dialog></template>
<style scoped>
.work-inspection{width:min(960px,calc(100vw - 24px));max-height:calc(100dvh - 24px);overflow:auto;overflow-wrap:anywhere}
.work-controls{display:flex;flex-wrap:wrap;gap:8px;align-items:center}.work-inspection button{white-space:normal;max-width:100%;overflow-wrap:anywhere;margin:3px}
.work-inspection button[aria-disabled=true],.work-inspection select[aria-disabled=true]{opacity:.45;cursor:default}
.work-inspection ul{list-style:none;padding:0}.work-inspection li{margin:8px 0}.work-inspection li p{margin:4px 0}
.work-inspection textarea{display:block;width:100%;resize:vertical;background:#1d1f2b;color:#f1f2f5;font:14px/1.5 monospace;tab-size:4}
.work-inspection textarea:focus-visible{outline:2px solid #a4ffff;outline-offset:3px}
</style>
