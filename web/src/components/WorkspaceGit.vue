<script setup lang="ts">
import {nextTick,onBeforeUnmount,ref,watch} from 'vue';
import {OperationError,type Client} from '../client';
import type {UUID} from '../protocol';
import type {GitHistory,GitChanges,GitDiff,GitMode,GitChange} from '../git';
const props=defineProps<{client:Client;workspace:UUID;project:string|null;valid:()=>boolean;verify:(current:()=>boolean,cancelled:Promise<void>)=>Promise<boolean>}>();
const emit=defineEmits<{close:[]}>();
const dialog=ref<HTMLDialogElement>(),heading=ref<HTMLElement>();
const section=ref<'history'|'changes'>('history'),history=ref<GitHistory|null>(null),changes=ref<GitChanges|null>(null),diff=ref<GitDiff|null>(null),selected=ref(''),mode=ref<GitMode>('unstaged'),loading=ref(false),error=ref(''),detail=ref(false),detailLabel=ref('');
let invalid=false,generation=0,cancel:(()=>void)|null=null,disposed=false;
function invalidate(){generation++;cancel?.();cancel=null;loading.value=false;}
function clear(){invalid=true;invalidate();history.value=null;changes.value=null;diff.value=null;detail.value=false;error.value='対象の接続、プロジェクトまたは端末が変わりました。閉じて開き直してください。';}
watch(()=>props.valid(),valid=>{if(!valid)clear();},{flush:'sync'});
async function read<T>(request:(cancelled:Promise<void>)=>Promise<T>,accept:(result:T)=>void){
 invalidate();diff.value=null;error.value='';if(!props.project){error.value='プロジェクトフォルダが設定されていません。';return;}if(invalid||!props.valid()){clear();return;}
 const g=generation;let stop!:()=>void;const cancelled=new Promise<void>(resolve=>{stop=resolve;});cancel=stop;loading.value=true;
 const current=()=>!disposed&&g===generation&&!invalid&&props.valid();
 try {const value=await request(cancelled);if(!current())return;await props.client.refreshState(current);if(!current())return;if(!await props.verify(current,cancelled)){if(current())clear();return;}if(current())accept(value);}
 catch(e){if(current()){if(e instanceof OperationError&&['file_stale','file_changed','git_changed','stale_connection','unauthorized'].includes(e.code))clear();else error.value=`Git を読み取れませんでした（${e instanceof Error?e.message:'不明なエラー'}）。`;}}
 finally{if(g===generation){loading.value=false;cancel=null;}}
}
function load(){detail.value=false;selected.value='';if(section.value==='history')void read(c=>props.client.gitHistory(props.workspace,c),v=>history.value=v);else void read(c=>props.client.gitChanges(props.workspace,c),v=>changes.value=v);}
function changeSection(s:'history'|'changes'){section.value=s;history.value=null;changes.value=null;load();}
function commit(id:string){selected.value=id;detail.value=true;detailLabel.value=`コミット ${id}`;void read(c=>props.client.gitCommitDiff(props.workspace,id,null,c),v=>diff.value=v);}
function selectable(row:GitChange){return !row.path.endsWith('/')&&(row.status==='??'?mode.value==='unstaged':row.status[mode.value==='staged'?0:1]!==' ');}
function worktree(path:string|null,row?:GitChange){if(path?.endsWith('/')||(row&&!selectable(row)))return;detail.value=true;detailLabel.value=`${mode.value==='staged'?'ステージ済み':'未ステージ'}: ${path??'全体'}`;selected.value=row?`${row.status}\0${row.path}`:'';void read(c=>props.client.gitWorktreeDiff(props.workspace,mode.value,path,c),v=>diff.value=v);}
function back(){invalidate();diff.value=null;detail.value=false;error.value='';}
function setMode(m:GitMode){if(mode.value===m)return;mode.value=m;back();selected.value='';}
function keyboard(e:KeyboardEvent){if(e.key!=='Tab'||!dialog.value)return;const stops=[...dialog.value.querySelectorAll<HTMLElement>('button:not(:disabled),[tabindex]')].filter(x=>x.tabIndex>=0&&x.getClientRects().length);const i=stops.indexOf(document.activeElement as HTMLElement);if(!stops.length){e.preventDefault();heading.value?.focus();}else if(e.shiftKey&&i<=0){e.preventDefault();stops.at(-1)?.focus();}else if(!e.shiftKey&&(i<0||i===stops.length-1)){e.preventDefault();stops[0]?.focus();}}
function close(){invalidate();dialog.value?.close();emit('close');}
void nextTick().then(()=>{if(!disposed){dialog.value?.showModal();heading.value?.focus();load();}});
onBeforeUnmount(()=>{disposed=true;invalidate();dialog.value?.close();});
</script>
<template><dialog ref="dialog" class="git-dialog" aria-labelledby="git-title" @cancel.prevent="close" @keydown="keyboard" @keydown.stop @keyup.stop @paste.stop>
<header><h2 id="git-title" ref="heading" tabindex="-1">プロジェクトの Git</h2><button @click="close">閉じる</button></header>
<p>プロジェクト: {{project??'未設定'}}</p><nav><button :aria-pressed="section==='history'" @click="changeSection('history')">履歴</button><button :aria-pressed="section==='changes'" @click="changeSection('changes')">変更</button><button @click="load">更新</button></nav>
<p v-if="loading" role="status">読み込み中…</p><p v-if="error" role="alert">{{error}}</p>
<template v-if="detail"><button @click="back">一覧に戻る</button><h3>{{detailLabel}}</h3><template v-if="diff"><p v-if="diff.status==='not_repository'">Git リポジトリではありません。</p><p v-else-if="diff.status==='commit_not_found'||diff.status==='not_commit'">コミットが見つかりません。</p><template v-else><p v-if="diff.status==='untracked'">未追跡ファイルの本文</p><p v-if="!diff.patch">{{diff.status==='untracked'?'未追跡ファイルの本文は空です。':'差分はありません。'}}</p><pre v-else tabindex="0">{{diff.patch}}</pre></template></template></template>
<template v-else-if="section==='history'&&history"><p v-if="history.status==='not_repository'">Git リポジトリではありません。</p><template v-else><p v-if="history.truncated">履歴は上限で打ち切られています。</p><p v-if="!history.commits.length">履歴はありません。</p><ol class="rows"><li v-for="c in history.commits" :key="c.id"><button :aria-pressed="selected===c.id" @click="commit(c.id)"><strong>{{c.id.slice(0,12)}}</strong> {{c.subject}} <span v-if="c.decorations">({{c.decorations}})</span><small>親: {{c.parents.length?c.parents.join(', '):'なし'}}{{c.parents.length>1?' · マージ':''}}</small></button></li></ol></template></template>
<template v-else-if="section==='changes'&&changes"><p v-if="changes.status==='not_repository'">Git リポジトリではありません。</p><template v-else><nav><button :aria-pressed="mode==='unstaged'" @click="setMode('unstaged')">未ステージ</button><button :aria-pressed="mode==='staged'" @click="setMode('staged')">ステージ済み</button><button @click="worktree(null)">全体の差分</button></nav><p v-if="!changes.files.length">変更はありません。</p><ul class="rows"><li v-for="(row,i) in changes.files" :key="i"><button :disabled="!selectable(row)" :aria-pressed="selected===`${row.status}\0${row.path}`" @click="worktree(row.path,row)"><code>{{row.status}}</code> {{row.path}}</button><small v-if="row.path.endsWith('/')">ディレクトリは単一ファイルとして表示できません。</small><small v-else-if="!selectable(row)">この行に選択中のモードの変更はありません。</small></li></ul></template></template>
</dialog></template>
<style scoped>
.git-dialog{width:min(960px,calc(100vw - 24px));max-height:calc(100dvh - 24px);overflow:auto;overflow-wrap:anywhere}.git-dialog header,.git-dialog nav{display:flex;align-items:center;gap:8px;flex-wrap:wrap}.git-dialog header{justify-content:space-between}.rows{padding-left:1.5em}.rows button{text-align:left;max-width:100%;white-space:normal;overflow-wrap:anywhere}.rows small{display:block}.git-dialog pre{white-space:pre;overflow:auto;max-height:55dvh;max-width:100%;padding:1em;background:var(--surface, #222)}
</style>
