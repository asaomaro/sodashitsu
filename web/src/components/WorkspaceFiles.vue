<script setup lang="ts">
import {computed,nextTick,onBeforeUnmount,ref,shallowRef,watch} from 'vue';
import type {Phase} from '../client';
import type {Workspace} from '../protocol';
import type {FileClient} from '../file-client';
import type {FileOperations,FileReadStamp} from '../file-operations';
import type {FileSearchMode} from '../files';
const props=defineProps<{open:boolean;phase:Phase;revision:number;explorer:FileClient;owner:FileOperations;workspace:Workspace|null}>();
const emit=defineEmits<{close:[];chooseMachine:[]}>();
const dialog=ref<HTMLDialogElement>(),heading=ref<HTMLElement>(),continuing=ref<HTMLButtonElement>();
const editor=ref<HTMLTextAreaElement>(),composing=ref(false);
const query=ref(''),mode=ref<FileSearchMode>('name'),caseSensitive=ref(false),message=ref('');
const confirm=shallowRef<{label:string;run:()=>void;opener:HTMLElement|null}|null>(null);
const doc=computed(()=>{void props.revision;return props.owner.document;}),result=computed(()=>{void props.revision;return props.owner.result;});
const listing=computed(()=>{void props.revision;return props.explorer.listing;}),results=computed(()=>{void props.revision;return props.explorer.results;});
const locked=computed(()=>{void props.revision;return props.owner.locked;}),readable=computed(()=>{void props.revision;return props.owner.canRead&&!props.explorer.waiting;});
const path=computed(()=>listing.value?.path??'');
let opener:HTMLElement|null=null,readStamp:FileReadStamp|null=null,readLine:number|null=null,previousDocument:string|null=null,generation=0,disposed=false;
function usable(e:HTMLElement|null):e is HTMLElement{return !!e?.isConnected&&!!e.getClientRects().length&&!e.matches(':disabled');}
function resetRead(){readStamp=null;props.owner.cancelRead();props.explorer.cancel();}
function finishClose(){resetRead();props.owner.clearDocument();confirm.value=null;emit('close');}
async function ask(label:string,run:()=>void,always=false){
 if(!always&&!doc.value?.dirty){run();return;}
 confirm.value={label,run,opener:document.activeElement as HTMLElement};const g=generation;
 await nextTick();if(!disposed&&props.open&&g===generation&&confirm.value)continuing.value?.focus();
}
function close(){if(composing.value)return;if(confirm.value){back();return;}void ask('未保存の入力を破棄して閉じますか？',finishClose);}
function chooseMachine(){
 if(composing.value||confirm.value||props.owner.busy)return;
 resetRead();emit('chooseMachine');
}
async function back(){const before=confirm.value;confirm.value=null;const g=generation;await nextTick();if(disposed||!props.open||g!==generation)return;if(doc.value?.dirty&&usable(editor.value??null))editor.value!.focus();else if(usable(before?.opener??null))before!.opener!.focus();else heading.value?.focus();}
function accept(){const action=confirm.value;if(!action)return;confirm.value=null;action.run();void focusHeading();}
async function focusHeading(){const g=generation;await nextTick();if(!disposed&&props.open&&g===generation)heading.value?.focus();}
function attempt(run:()=>void){try{message.value='';run();}catch{message.value='操作できませんでした。接続・対象と入力の形式を確認してください。';}}
function currentAction(run:()=>void){const g=props.explorer.generation;return ()=>{if(g!==props.explorer.generation||!props.explorer.available){message.value='現在の接続または対象が変わりました。入力を保持しました。';return;}attempt(run);};}
function openFile(file:string,line:number|null=null){if(!readable.value||composing.value)return;void ask('未保存の入力を破棄してファイルを読み込みますか？',currentAction(()=>{
 resetRead();readStamp=props.owner.beginRead(file);readLine=line;previousDocument=props.explorer.document?.document_id??null;props.explorer.read(file);
}));}
function refresh(){if(!props.explorer.available||locked.value||props.explorer.waiting)return;void ask('未保存の入力を破棄して一覧を更新しますか？',currentAction(()=>{resetRead();props.owner.clearDocument();props.explorer.refresh();}));}
function list(file:string){if(!readable.value||file===path.value)return;attempt(()=>{resetRead();props.explorer.list(file);});}
function search(){if(!readable.value||composing.value||query.value==='')return;attempt(()=>{resetRead();props.explorer.search(path.value,query.value,mode.value,caseSensitive.value);});}
function edit(event:Event){const input=event.target as HTMLTextAreaElement;try{props.owner.edit(input.value);message.value='';}catch{input.value=doc.value?.draft??'';message.value='本文はUTF-8で512KiB以内、NULなしで入力してください。';}}
function save(){if(!props.owner.readOnly&&props.owner.canSave&&!composing.value){message.value='';void props.owner.save().catch(()=>{message.value='保存要求を開始できませんでした。';});}}
function check(){if(props.owner.canCheck)void props.owner.check().catch(()=>{message.value='保存結果を確認できませんでした。';});}
function forget(){void ask('結果の追跡を終了しますか？ サーバの保存は取り消されません。次の保存には明示的な再読込が必要です。',()=>attempt(()=>props.owner.forgetResult()),true);}
function keyboard(event:KeyboardEvent){
 if(event.isComposing||composing.value||event.keyCode===229){if((event.ctrlKey||event.metaKey)&&event.key.toLowerCase()==='s')event.preventDefault();return;}
 if(!props.owner.readOnly&&(event.ctrlKey||event.metaKey)&&!event.altKey&&event.key.toLowerCase()==='s'){event.preventDefault();if(!confirm.value)save();return;}
 if(event.key!=='Tab'||!dialog.value?.open)return;
 const stops=[...dialog.value.querySelectorAll<HTMLElement>('button,input,select,textarea,a[href],[tabindex]')].filter(e=>e.tabIndex>=0&&usable(e)),index=stops.indexOf(document.activeElement as HTMLElement);
 if(!stops.length){event.preventDefault();heading.value?.focus();}else if(event.shiftKey&&index<=0){event.preventDefault();stops.at(-1)!.focus();}else if(!event.shiftKey&&(index<0||index===stops.length-1)){event.preventDefault();stops[0]!.focus();}
}
watch(()=>props.revision,()=>{
 if(!readStamp)return;
 if(!props.explorer.waiting){
  const stamp=readStamp,read=props.explorer.document;readStamp=null;
  try{if(read&&read.document_id!==previousDocument){if(props.owner.completeRead(stamp,read)&&readLine!==null)void revealLine(read.document_id,readLine);}else props.owner.cancelRead();}catch{props.owner.cancelRead();message.value='読込結果を確認できませんでした。入力を保持しました。';}
 }
},{flush:'sync'});
async function revealLine(id:string,line:number){const g=generation;await nextTick();const d=props.owner.document,input=editor.value;if(disposed||!props.open||g!==generation||!input||d?.read.document_id!==id||d.stale||d.dirty)return;const parts=input.value.split('\n'),row=Math.min(Math.max(line,1),parts.length)-1;let start=0;for(let i=0;i<row;i++)start+=parts[i]!.length+1;input.setSelectionRange(start,start+parts[row]!.length);const height=Number.parseFloat(getComputedStyle(input).lineHeight);input.scrollTop=Math.max(0,row*height-input.clientHeight/2);}
watch(()=>props.open,async(open,wasOpen)=>{
 const g=++generation;confirm.value=null;message.value='';composing.value=false;
 if(!open){readStamp=null;dialog.value?.close();if(wasOpen&&props.phase!=='auth_required'){if(usable(opener))opener.focus();else document.querySelector<HTMLElement>('[data-files-opener]:not(:disabled),.app-header button:not(:disabled)')?.focus();}return;}
 opener=document.activeElement as HTMLElement;query.value='';await nextTick();if(disposed||!props.open||g!==generation)return;dialog.value?.showModal();heading.value?.focus();
},{flush:'post'});
function closed(event:Event){if(event.target===dialog.value&&!dialog.value?.open&&props.open){void nextTick().then(()=>{if(props.open&&!disposed)dialog.value?.showModal();});close();}}
function dispose(){disposed=true;generation++;readStamp=null;dialog.value?.close();}
defineExpose({dispose});onBeforeUnmount(dispose);
const phaseNames:Record<string,string>={preparing:'送信準備中',sent:'送信済み・応答待ち',known:'結果を確認済み',rejected:'受付拒否',not_sent:'未送信',unknown:'結果不明'};
const stateNames:Record<string,string>={idle:'未受付',queued:'待機中',writing:'書込中',committed:'置換の処理中',saved:'保存済み',failed:'失敗',cancelled:'取消済み',unknown:'結果不明'};
</script>
<template><dialog ref="dialog" class="extension-manager workspace-files" aria-labelledby="files-title" @cancel.prevent="close" @close="closed" @keydown="keyboard" @keydown.stop @keyup.stop @compositionstart="composing=true" @compositionend="composing=false" @paste.stop @copy.stop @cut.stop @wheel.stop>
 <div class="extension-header"><h2 id="files-title" ref="heading" tabindex="-1">プロジェクトのファイル</h2><button type="button" class="quiet" @click="close">閉じる</button></div>
 <template v-if="confirm"><h3>{{confirm.label}}</h3><div class="dialog-actions"><button ref="continuing" type="button" @click="back">編集を続ける</button><button type="button" class="danger" @click="accept">確認して続行</button></div></template>
 <div v-show="!confirm" :inert="!!confirm">
  <p>ワークスペース: {{workspace?.label??'未選択'}} · プロジェクト: {{workspace?.project_dir??'未設定'}}</p>
  <button v-if="doc?.dirty || result" type="button" :disabled="owner.busy || composing" @click="chooseMachine">接続先を切り替える</button>
  <p v-if="!workspace?.project_dir">{{owner.readOnly ? '接続先のワークスペースにプロジェクトフォルダが設定されていません。' : '「アプリ/ビュー」でプロジェクトフォルダを設定してください。端末の作業フォルダからは推測しません。'}}</p>
  <p v-if="phase!=='ready'" role="status">接続の復旧を待っています。<span v-if="!owner.readOnly">入力と既知の保存結果を保持しています。</span></p>
  <p v-if="message" role="alert">{{message}}</p><p v-if="explorer.problem" role="alert">ファイル操作を完了できませんでした（{{explorer.problem}}）。自動再試行はしません。</p>
  <button type="button" :aria-disabled="!explorer.available||locked||explorer.waiting" @click="refresh">一覧を更新</button>
  <p v-if="explorer.waiting" role="status">現在のファイルを確認しています。</p>
  <nav aria-label="フォルダの移動"><button type="button" :aria-disabled="!readable||path===''" @click="list('')">プロジェクト直下</button><button type="button" :aria-disabled="!readable||path===''" @click="list(path.split('/').slice(0,-1).join('/'))">上のフォルダ</button><span>{{path||'/'}}</span></nav>
  <form @submit.prevent="search"><label>検索語<input v-model="query" maxlength="256"></label><label for="files-mode">検索方法</label><select id="files-mode" v-model="mode"><option value="name">ファイル名</option><option value="text">本文（文字列）</option></select><label><input v-model="caseSensitive" type="checkbox">大文字・小文字を区別</label><button type="submit" :aria-disabled="!readable||query===''">検索</button></form>
  <section aria-label="ファイル一覧"><ul><li v-for="entry in listing?.entries??[]" :key="entry.name"><button type="button" :aria-disabled="!readable" @click="entry.kind==='directory'?list(path?path+'/'+entry.name:entry.name):openFile(path?path+'/'+entry.name:entry.name)">{{entry.kind==='directory'?'フォルダ: ':'ファイル: '}}{{entry.name}}</button></li></ul><p v-if="listing?.limited">一覧は上限で打ち切りました。</p><p v-if="listing?.skipped">一覧で読み取れなかった項目があります。</p></section>
  <section v-if="results" aria-label="検索結果"><h3>「{{results.query}}」の検索結果</h3><ul><li v-for="(match,index) in results.matches" :key="index"><button type="button" :aria-disabled="!readable" @click="openFile(match.path,match.line)">{{match.path}}{{match.line===null?'':':'+match.line}}</button><pre v-if="match.snippet!==null">{{match.snippet}}</pre></li></ul><p v-if="results.limited">検索は上限で打ち切りました。</p><p v-if="results.skipped">検索で読み取れなかった項目があります。</p><p v-if="!results.matches.length">一致するファイルはありません。</p></section>
  <section v-if="doc" :aria-label="owner.readOnly?'ファイルの閲覧':'ファイルの編集'"><h3>{{doc.read.path}}</h3><p>読込元: {{doc.scope.project_dir}}</p><p v-if="doc.stale" role="status">{{owner.readOnly?'最新の内容を確認するには再読込してください。':'読込時の対象は現在の対象と異なります。入力を保持しています。保存には明示的な再読込が必要です。'}}</p><p v-if="!doc.read.writable">このファイルは読取専用です。</p><p v-if="doc.dirty">未保存の入力があります。</p><p v-if="doc.external" role="alert">保存後に外部更新を検出しました。入力を保持しています。</p>
   <label v-if="owner.readOnly">ファイル本文<textarea ref="editor" :value="doc.read.text" readonly rows="14" spellcheck="false" /></label>
   <label v-else>ファイル本文<textarea ref="editor" :value="doc.draft" :readonly="locked||!doc.read.writable" rows="14" spellcheck="false" @input="edit" /></label>
   <button v-if="!owner.readOnly" type="button" :disabled="!owner.canSave||composing" @click="save">保存</button><button type="button" :aria-disabled="!readable" @click="openFile(doc.read.path)">ファイルを再読込</button>
   <template v-if="doc.external"><button type="button" :disabled="locked" @click="owner.keepDraft()">入力を保持して編集を続ける</button><button type="button" :disabled="locked" @click="ask('未保存の入力を破棄し、読み取った外部更新を採用しますか？',()=>owner.discardDraft(),true)">外部更新を採用</button></template>
  </section>
  <section v-if="result" aria-label="ファイル保存の結果"><h3>保存結果: {{result.path}}</h3><p>保存ID: <code>{{result.document_id}}</code></p><p>{{result.project}}</p><p role="status">{{phaseNames[result.phase]}}{{result.receipt?' · '+stateNames[result.receipt.state]:''}}</p><p v-if="result.receipt">処理の反映: {{result.receipt.effect}} · 後片付け未完了: {{result.receipt.cleanup_incomplete?'あり':'なし'}}</p><p v-if="result.receipt?.error">{{result.receipt.error}}</p><p v-if="result.problem">{{result.problem}}</p><p>保存要求は自動再送しません。「結果を確認」は元の保存結果だけを確認します。</p><button type="button" :disabled="!owner.canCheck" @click="check">結果を確認</button><button type="button" :disabled="owner.busy||(owner.locked&&result.phase!=='unknown')" @click="forget">結果の追跡を終了</button></section>
 </div>
</dialog></template>
<style scoped>
.workspace-files{width:min(960px,calc(100vw - 24px));max-height:calc(100dvh - 24px);overflow:auto;overflow-wrap:anywhere}
.workspace-files nav,.workspace-files .dialog-actions{display:flex;flex-wrap:wrap;gap:8px;align-items:center}
.workspace-files button{white-space:normal;max-width:100%;overflow-wrap:anywhere;margin:3px}
.workspace-files button[aria-disabled=true]{opacity:.45;cursor:default}
.workspace-files ul{list-style:none;padding:0}.workspace-files li{margin:4px 0}
.workspace-files pre{white-space:pre-wrap;overflow-wrap:anywhere;max-width:100%}
.workspace-files textarea{display:block;width:100%;resize:vertical;background:#1d1f2b;color:#f1f2f5;font:14px/1.5 monospace;tab-size:4}
.workspace-files textarea:focus-visible{outline:2px solid #a4ffff;outline-offset:3px}
.workspace-files input[type=checkbox]{display:inline-block;width:auto}
</style>
