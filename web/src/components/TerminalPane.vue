<script setup lang="ts">
import type { ResizeObservation } from '../resize';
import { TerminalImages } from '../terminal-images';
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { DirectSearchAddon, DirectTerminal as Terminal } from '../direct-terminal';
import { NativeDisplay, safeLink } from '../terminal';
import { LatestFileLookup, LatestProviderResponses } from '../terminal-file-link-controller';
import { fileCandidates, type NativeFileLink } from '../terminal-file-links';
import { TerminalFileError, type TerminalFilePort, type ResolveResult } from '../terminal-file-api';
import { readTerminalFileLocality, terminalFileLocalityChanged } from '../terminal-file-preferences';
import { kittyKey, pasteInput, textInput, utf8Mouse } from '../keyboard';
import { beginClipboardKey, clipboardKeyPress, imageFromPaste, nativeClipboardRequestId, nativeClipboardStart, readClipboardImage, readNativeClipboardImage, type ClipboardImageInput } from '../clipboard-image';
import { terminalDrag, fileFocusRestorable, readTerminalDrop, validateDroppedFiles, type DroppedFileInput } from '../dropped-file';
import type { Snapshot } from '../protocol';
const props=defineProps<{enabled:boolean;blocked:boolean;resizable:boolean;clipboardImages?:boolean;droppedFiles?:boolean;fileUnsupported?:boolean;fileOwner?:(run:string)=>(()=>boolean)|null;terminalFiles?:(run:string)=>TerminalFilePort|null}>();
const emit=defineEmits<{input:[Uint8Array,(() => boolean)?];clipboardImage:[ClipboardImageInput];droppedFile:[DroppedFileInput];resize:[ResizeObservation];escapeUI:[];notice:[string]}>();
const host=ref<HTMLElement>(),painted=ref(false);let term:Terminal|null=null,display:NativeDisplay|null=null,snapshot:Snapshot|null=null;
let images:TerminalImages|null=null;
let searchAddon:DirectSearchAddon|null=null;
const searchOpen=ref(false),searchQuery=ref(''),searchNotFound=ref(false),searchInput=ref<HTMLInputElement>();
const copyMode=ref(false),copyCursor=ref({row:0,col:0}),copyAnchor=ref<{row:number;col:number}|null>(null);

function openSearch(){
  if(!term||!painted.value||props.blocked)return;
  searchOpen.value=true;searchNotFound.value=false;
  void nextTick(()=>{searchInput.value?.focus();searchInput.value?.select();});
}
function closeSearch(){
  searchOpen.value=false;searchNotFound.value=false;searchAddon?.clearDecorations();
  if(props.enabled&&!props.blocked)focus();
}
function runSearch(dir:1|-1){
  if(!searchAddon||!searchQuery.value){searchNotFound.value=false;return;}
  const ok=dir===1?searchAddon.findNext(searchQuery.value):searchAddon.findPrevious(searchQuery.value);
  searchNotFound.value=!ok;
}
function onSearchKeydown(event:KeyboardEvent){
  event.stopPropagation();
  if(event.key==='Escape'){event.preventDefault();closeSearch();return;}
  if(event.key==='Enter'){event.preventDefault();runSearch(event.shiftKey?-1:1);}
}
function applyCopySelection(){
  if(!term)return;
  const cur=copyCursor.value,anc=copyAnchor.value;
  const maxRow=Math.max(0,term.buffer.active.length-1),maxCol=Math.max(0,term.cols-1);
  cur.row=Math.max(0,Math.min(maxRow,cur.row));
  cur.col=Math.max(0,Math.min(maxCol,cur.col));
  const vp=term.buffer.active.viewportY;
  if(cur.row<vp)term.scrollToLine(cur.row);
  else if(cur.row>=vp+term.rows)term.scrollToLine(Math.max(0,cur.row-term.rows+1));
  if(!anc){term.select(cur.col,cur.row,1);return;}
  const forward=anc.row<cur.row||(anc.row===cur.row&&anc.col<=cur.col);
  const start=forward?anc:cur,end=forward?cur:anc;
  const len=(end.row-start.row)*term.cols+(end.col-start.col)+1;
  term.select(start.col,start.row,Math.max(1,len));
}
function enterCopyMode(){
  if(!term||!painted.value||props.blocked)return;
  const buf=term.buffer.active;
  copyMode.value=true;
  copyAnchor.value=null;
  copyCursor.value={row:buf.baseY+buf.cursorY,col:buf.cursorX};
  applyCopySelection();
  focus();
}
function exitCopyMode(){
  copyMode.value=false;copyAnchor.value=null;
  term?.clearSelection();
  if(props.enabled&&!props.blocked)focus();
}
function handleCopyModeKey(event:KeyboardEvent):boolean{
  if(!copyMode.value||!term)return false;
  event.preventDefault();event.stopPropagation();
  if(event.type!=='keydown')return true;
  const buf=term.buffer.active,maxRow=Math.max(0,buf.length-1),maxCol=Math.max(0,term.cols-1);
  const cur=copyCursor.value;
  switch(event.key){
    case 'Escape':case 'q':exitCopyMode();return true;
    case 'h':case 'ArrowLeft':cur.col=Math.max(0,cur.col-1);applyCopySelection();return true;
    case 'l':case 'ArrowRight':cur.col=Math.min(maxCol,cur.col+1);applyCopySelection();return true;
    case 'k':case 'ArrowUp':cur.row=Math.max(0,cur.row-1);applyCopySelection();return true;
    case 'j':case 'ArrowDown':cur.row=Math.min(maxRow,cur.row+1);applyCopySelection();return true;
    case '0':case 'Home':cur.col=0;applyCopySelection();return true;
    case '$':case 'End':cur.col=maxCol;applyCopySelection();return true;
    case 'PageUp':cur.row=Math.max(0,cur.row-Math.max(1,term.rows-2));applyCopySelection();return true;
    case 'PageDown':cur.row=Math.min(maxRow,cur.row+Math.max(1,term.rows-2));applyCopySelection();return true;
    case 'g':cur.row=0;cur.col=0;applyCopySelection();return true;
    case 'G':cur.row=maxRow;cur.col=0;applyCopySelection();return true;
    case 'v':case ' ':copyAnchor.value=copyAnchor.value?null:{row:cur.row,col:cur.col};applyCopySelection();return true;
    case '/':openSearch();return true;
    case 'n':runSearch(1);return true;
    case 'N':runSearch(-1);return true;
    case 'y':case 'Enter':void copy().then(()=>exitCopyMode());return true;
    default:
      if(event.ctrlKey&&event.key.toLowerCase()==='b'){cur.row=Math.max(0,cur.row-Math.max(1,term.rows-2));applyCopySelection();return true;}
      if(event.ctrlKey&&event.key.toLowerCase()==='f'){cur.row=Math.min(maxRow,cur.row+Math.max(1,term.rows-2));applyCopySelection();return true;}
      return true;
  }
}
let observer:ResizeObserver|null=null,timer:ReturnType<typeof setTimeout>|undefined,composition=false,disposed=false;
let layout:ReadonlyMap<string,string>|undefined;
let keyTextSent:string|null=null,compositionFinishing=false;
let clipboardScope=new AbortController(),fileDropScope=new AbortController();
const fileButton=ref<HTMLButtonElement>(),cancelButton=ref<HTMLButtonElement>(),fileState=ref('');
type Picker = { input:HTMLInputElement; run:string; started:number; blurred:boolean; returned:boolean; result:File[]|null|undefined; invalid:boolean; owner:()=>boolean; operation:number };
let fileCancel:AbortController|null=null, picker: Picker|null=null, fileOperation=0, focusRevision=0, restoringPickerFocus=false;
const fileOwned=()=>document.activeElement===term?.textarea||document.activeElement===cancelButton.value||!!linkDialog.value?.open&&linkDialog.value.contains(document.activeElement);
function progress(state:string, operation:number, owner:(()=>boolean)|null, run:string){
  if(operation!==fileOperation)return;
  const labels:Record<string,string>={sending:'送信中（最大8件・合計256 MiB）',sent:'端末へ送信しました',complete:'貼り付けました',partial:'一部のみ貼り付けます',partial_complete:'確定済みの一部を貼り付けました。保存済みのコピーが残る場合があります。',failed:'送信できませんでした。保存結果が不明なコピーが残る場合があります。',invalidated:'入力先が変わったため送信を中止しました。',timeout:'待ち時間を超えたため貼り付けませんでした。保存済みのコピーが残る場合があります。',cancelled:'取り消しました。保存済みのコピーが残る場合があります。'};
  fileState.value=labels[state]??state;
  if(['sent','complete','partial_complete','timeout','cancelled','invalidated','failed'].includes(state)){
    const restore=document.activeElement===cancelButton.value, revision=focusRevision, button=cancelButton.value;
    fileCancel=null;
    if(restore)void nextTick(()=>{if(fileFocusRestorable(operation,fileOperation,revision,focusRevision,owner?.()===true,snapshot?.header.run_id===run,
      document.activeElement===document.body||document.activeElement===button))focus();});
  }
}
function submitFiles(files:File[]|undefined, beganAt:number, owner?:()=>boolean, fileUris?:string[], locality=readTerminalFileLocality()){
  if(fileCancel){emit('notice','dropped_file_busy');return;}
  if(!snapshot)return;
  const checked=fileUris?.length?{files}:validateDroppedFiles(files??[]);if('code' in checked){emit('notice',checked.code);return;}
  const operation=++fileOperation,run=snapshot.header.run_id;
  let target=owner??props.fileOwner?.(run)??null;
  fileCancel=new AbortController();let admitted=false;
  emit('droppedFile',{files:checked.files,fileUris,locality,run,beganAt,scope:fileDropScope.signal,cancel:fileCancel.signal,
    modes:()=>props.enabled&&painted.value&&!props.blocked&&!disposed&&fileOwned()?snapshot?.header.input??null:null,
    progress:state=>{admitted=true;if(state==='sending'&&!target)target=props.fileOwner?.(run)??null;progress(state,operation,target,run);}});
  if(!admitted)fileCancel=null;
}
function cancelFile(){fileCancel?.abort();}
function finishPicker(){
  const p=picker;if(!p||p.invalid||p.result===undefined||p.blurred&&!p.returned)return;
  picker=null;p.input.remove();
  if(!p.owner()||p.operation!==fileOperation||!props.enabled||props.blocked||!snapshot||snapshot.header.run_id!==p.run||!document.hasFocus())return;
  if(p.result?.length){try{restoringPickerFocus=true;focus();}finally{restoringPickerFocus=false;}submitFiles(p.result,performance.now(),p.owner);}
  else {fileState.value='ファイル選択を取り消しました。';if(document.activeElement===fileButton.value||document.activeElement===document.body)fileButton.value?.focus();}
}
function openPicker(){
  if(!props.enabled||props.blocked||!snapshot||!painted.value||picker)return;
  const owner=props.fileOwner?.(snapshot.header.run_id);if(!owner||!owner())return;
  resetFileDrop();const operation=++fileOperation;
  const input=document.createElement('input');input.type='file';input.multiple=true;input.style.display='none';document.body.append(input);
  const p: Picker={input,run:snapshot.header.run_id,started:performance.now(),blurred:false,returned:false,result:undefined,invalid:false,owner,operation};picker=p;
  input.addEventListener('change',()=>{p.result=Array.from(input.files??[]);finishPicker();},{once:true});
  input.addEventListener('cancel',()=>{p.result=null;finishPicker();},{once:true});
  try {if(typeof input.showPicker==='function')input.showPicker();else input.click();} catch {p.invalid=true;picker=null;input.remove();emit('notice','dropped_file_invalid');}
}
function invalidatePicker(){if(picker){picker.invalid=true;picker.input.remove();picker=null;}}
function pickerBlur(){if(picker&&!picker.blurred&&performance.now()-picker.started<=750&&document.visibilityState==='visible'&&(document.activeElement===fileButton.value||document.activeElement===picker.input)){picker.blurred=true;return;}invalidatePicker();resetFileDrop();}
function pickerFocus(){if(picker?.blurred){picker.returned=true;finishPicker();}}

// File links have their own ownership; opening this dialog must not revoke a drop.
type Found = { link: NativeFileLink; result: Exclude<ResolveResult,{kind:'unavailable'}> };
const linkTried=ref(false);
const linkDialog=ref<HTMLDialogElement>(), linkSelect=ref<HTMLSelectElement>(), linkMessage=ref(''), linkItems=ref<Found[]>([]), linkIndex=ref(0), linkBusy=ref(false), linkMode=ref<'open'|'download'>('download');
let linkLocality=readTerminalFileLocality();
let linkPort:TerminalFilePort|null=null, linkSnapshot:Snapshot|null=null, linkRevision=0, linkAction:string|null=null, linkOpener:HTMLElement|null=null, asked=0;
const linkCache=new Map<string,{at:number; snapshot:Snapshot; port:TerminalFilePort; items:Found[]}>();
const lookupQueue=new LatestFileLookup(), providerResponses=new LatestProviderResponses();
function linkCurrent(revision:number,port:TerminalFilePort,paint:Snapshot){return !disposed&&props.enabled&&!props.blocked&&painted.value&&revision===linkRevision&&port.current()&&display?.paintedSnapshot()===paint&&snapshot?.header.run_id===paint.header.run_id;}
async function cancelLink(port:TerminalFilePort|null,id:string|null){if(port&&id)try{await port.cancel(id);}catch{/* the original binding may already be gone */}}
function closeLinks(restore=true){
 const port=linkPort,id=linkAction,opener=linkOpener; ++linkRevision; ++asked;lookupQueue.invalidate();providerResponses.invalidate();linkPort=null;linkSnapshot=null;linkAction=null;linkBusy.value=false;linkItems.value=[];linkDialog.value?.close();
 if(id)void cancelLink(port,id);linkTried.value=false;
 const revision=linkRevision;if(restore&&props.enabled&&!props.blocked&&port?.current()&&opener?.isConnected&&(document.activeElement===document.body||document.activeElement===linkDialog.value))void nextTick(()=>{if(revision===linkRevision&&props.enabled&&!props.blocked&&port.current()&&opener.isConnected&&(document.activeElement===document.body||document.activeElement===linkDialog.value))opener.focus();});
}
async function lookup(row:number,port:TerminalFilePort,paint:Snapshot):Promise<Found[]>{
 const found=fileCandidates(paint,row), key=found.rowKeys.join('\u0000'), cached=linkCache.get(key), sequence=++asked;
 if(cached&&cached.snapshot===paint&&cached.port.current()&&port.current()&&performance.now()-cached.at<3000){lookupQueue.invalidate();return cached.items;}
 if(!found.candidates.length){lookupQueue.invalidate();return [];}
 return await lookupQueue.run(async(signal,current)=>{
  if(sequence!==asked||!port.current()||display?.paintedSnapshot()!==paint)return [];
  const results=await port.resolve(found.candidates.map(item=>item.candidate),null,signal);
  if(!current()||sequence!==asked||!port.current()||display?.paintedSnapshot()!==paint)return [];
  const items:Found[]=[];found.candidates.forEach((link,i)=>{const result=results[i];if(result&&result.kind!=='unavailable')items.push({link,result});});
  linkCache.delete(key);linkCache.set(key,{at:performance.now(),snapshot:paint,port,items});while(linkCache.size>32)linkCache.delete(linkCache.keys().next().value!);return items;
 })??[];
}
function openVisibleLinks(){if(term)void openLinks(term.buffer.active.baseY+term.buffer.active.cursorY);}
async function openLinks(row:number,selected?:NativeFileLink){
 if(!props.enabled||props.blocked||!snapshot||!display||!painted.value)return;
 const paint=display.paintedSnapshot(),port=props.terminalFiles?.(snapshot.header.run_id);if(!paint||!port||!port.current())return;
 closeLinks(false);const revision=++linkRevision;linkPort=port;linkSnapshot=paint;linkOpener=document.activeElement as HTMLElement;linkMessage.value='候補を確認しています…';linkBusy.value=true;linkLocality=readTerminalFileLocality();
 await nextTick();if(!linkCurrent(revision,port,paint))return;linkDialog.value?.showModal();linkSelect.value?.focus();
 try {const info=port.remote||linkLocality!=='auto'?null:await port.info();if(!linkCurrent(revision,port,paint))return;linkMode.value=!port.remote&&(linkLocality==='local'||linkLocality==='auto'&&info?.auto==='local')?'open':'download';const items:Found[]=[];if(selected)items.push(...await lookup(row,port,paint));else if(term){const seen=new Set<string>();for(let y=term.buffer.active.viewportY;y<term.buffer.active.viewportY+term.rows;y++){const keys=fileCandidates(paint,y).rowKeys.join('\u0000');if(!keys||seen.has(keys))continue;seen.add(keys);items.push(...await lookup(y,port,paint));if(!linkCurrent(revision,port,paint))return;}}if(!linkCurrent(revision,port,paint))return;linkItems.value=items;linkIndex.value=Math.max(0,items.findIndex(item=>item.link.candidate.value===selected?.candidate.value&&item.link.candidate.kind===selected?.candidate.kind));linkMessage.value=items.length?'':'開けるファイルが見つかりません。';}
 catch(error) {if(linkCurrent(revision,port,paint))linkMessage.value=error instanceof TerminalFileError&&error.code==='unsupported'?'接続先はファイル取得に対応していません。':'ファイルを確認できませんでした。';}
 finally{if(linkCurrent(revision,port,paint))linkBusy.value=false;}
}
async function performLink(){
 const port=linkPort,paint=linkSnapshot,item=linkItems.value[linkIndex.value],revision=linkRevision;if(!port||!paint||!item||linkBusy.value||linkTried.value||!linkCurrent(revision,port,paint))return;
 linkBusy.value=true;linkMessage.value='確認しています…';const locality=linkLocality;let id:string|null=null;
 try{
  let purpose:'open'|'download'=linkMode.value;
  if(purpose==='download'&&item.result.kind==='directory'){linkMessage.value='別のマシンのフォルダーは取得できません。';return;}
  try {id=(await port.prepare(item.link.candidate,item.result,purpose,locality)).action_id;}
  catch(error){if(purpose==='open'&&item.result.kind==='file'&&error instanceof TerminalFileError&&error.code==='open_unavailable'){purpose='download';id=(await port.prepare(item.link.candidate,item.result,purpose,locality)).action_id;}else throw error;}
  if(!linkCurrent(revision,port,paint)){void cancelLink(port,id);return;}linkAction=id;linkTried.value=false;
  if(purpose==='open'){
   try{const result=await port.open(id,locality);if(!linkCurrent(revision,port,paint))return;linkTried.value=true;linkMessage.value=result.state==='handed_off'?'開く操作を渡しました。':result.state==='accepted'?'開く操作を受け付けました。':result.state==='failed'?'開く操作に失敗しました。':'開く操作の結果を確認してください。';}
   catch(error){if(!linkCurrent(revision,port,paint))return;linkTried.value=true;if(error instanceof TerminalFileError&&error.code==='open_unavailable'&&item.result.kind==='file'&&linkCurrent(revision,port,paint)){linkAction=null;void cancelLink(port,id);id=(await port.prepare(item.link.candidate,item.result,'download',locality)).action_id;if(!linkCurrent(revision,port,paint)){void cancelLink(port,id);return;}linkAction=id;linkTried.value=false;purpose='download';}else throw error;}
  }
  if(purpose==='download'){
   const anchor=document.createElement('a');anchor.href=port.downloadUrl(id);anchor.rel='noreferrer';anchor.download='';anchor.style.display='none';document.body.append(anchor);linkTried.value=true;anchor.click();anchor.remove();linkMessage.value='ダウンロードを開始しました。';
   try{const state=await port.status(id);if(linkCurrent(revision,port,paint))linkMessage.value=state.transport?.state==='interrupted'||state.transport?.state==='failed'?'転送が中断されました。':state.transport?.state==='unknown'||state.state==='unknown'?'転送の結果を確認できません。ブラウザーのダウンロード一覧を確認してください。':state.state==='failed'||state.state==='interrupted'?'ファイルの送出を完了できませんでした。':state.state==='sent'&&(!state.transport||state.transport.state==='sent')?'ファイルを送出しました。保存結果はブラウザーで確認してください。':'ダウンロードを受け付けました。保存結果はブラウザーで確認してください。';}catch{/* GET or its result may be unknown */}
  }
 }catch {if(linkCurrent(revision,port,paint)){if(id&&!linkTried.value){linkAction=null;void cancelLink(port,id);}linkMessage.value='操作を完了できませんでした。結果を確認できない場合があります。';}}
 finally{if(linkCurrent(revision,port,paint))linkBusy.value=false;}
}
function linkKeyboard(event:KeyboardEvent){event.stopPropagation();if(event.key!=='Tab'||!linkDialog.value)return;const stops=[...linkDialog.value.querySelectorAll<HTMLElement>('button:not(:disabled),select:not(:disabled)')];if(!stops.length)return;const i=stops.indexOf(document.activeElement as HTMLElement);if(event.shiftKey&&i<=0){event.preventDefault();stops.at(-1)?.focus();}else if(!event.shiftKey&&(i<0||i===stops.length-1)){event.preventDefault();stops[0]?.focus();}}

let markReady!:()=>void;const mountedReady=new Promise<void>(resolve=>{markReady=resolve;});
const handlers:(()=>void)[]=[];
const allowed=()=>props.enabled&&painted.value&&!props.blocked&&!disposed&&document.activeElement===term?.textarea;
function send(value:string){if(allowed())emit('input',new TextEncoder().encode(value));}
function clipboardImage(read:ClipboardImageInput['read'],fallback?:string,onFallback?:()=>void){
  emit('clipboardImage',{read,fallback,onFallback,scope:clipboardScope.signal,modes:()=>allowed()?snapshot?.header.input??null:null});
}
function resetClipboard(){clipboardScope.abort();clipboardScope=new AbortController();}
function resetFileDrop(){fileDropScope.abort();fileDropScope=new AbortController();}
function canDrop(event:DragEvent):boolean{
  return !!props.droppedFiles&&painted.value&&!props.blocked&&!disposed&&snapshot!==null&&terminalDrag(event.dataTransfer);
}
function listen<K extends keyof HTMLElementEventMap>(element:HTMLElement,name:K,handler:(event:HTMLElementEventMap[K])=>void,capture=false){element.addEventListener(name,handler,capture);handlers.push(()=>element.removeEventListener(name,handler,capture));}
function fit(){
  if(!term||!host.value||!snapshot||!props.resizable||props.blocked)return;
  const screen=host.value.querySelector('.xterm-screen')?.getBoundingClientRect(),box=host.value.getBoundingClientRect();
  if(!screen?.width||!screen.height||box.width<10||box.height<10)return;
  const cellWidth=screen.width/term.cols,cellHeight=screen.height/term.rows,limits=snapshot.header.limits;
  const padding=getComputedStyle(host.value),gutter=host.value.querySelector('.scrollbar.vertical')?.getBoundingClientRect().width??0;
  const width=host.value.clientWidth-parseFloat(padding.paddingLeft)-parseFloat(padding.paddingRight)-gutter;
  const height=host.value.clientHeight-parseFloat(padding.paddingTop)-parseFloat(padding.paddingBottom);
  let cols=Math.max(limits.min_columns,Math.min(limits.max_columns,Math.floor(width/cellWidth)));
  const rows=Math.max(1,Math.min(limits.max_rows,Math.floor(height/cellHeight)));
  cols=Math.min(cols,Math.floor(limits.visible_cells/rows),Math.floor(limits.allocated_cells/(2*rows+limits.scrollback)));
  if(cols<limits.min_columns)return;
  const pixelWidth=Math.min(65535,Math.round(cols*cellWidth)),pixelHeight=Math.min(65535,Math.round(rows*cellHeight));
  if(pixelWidth>0&&pixelHeight>0)emit('resize',{size:[cols,rows,pixelWidth,pixelHeight],snapshotGrid:[snapshot.header.cols,snapshot.header.rows]});
}
async function copy(){if(!term?.hasSelection())return;try{await navigator.clipboard.writeText(display?.selectionText()??'');}catch{emit('notice','clipboard_unavailable');}}
function scheduleFit(){clearTimeout(timer);timer=setTimeout(fit,150);}
async function apply(value:Snapshot,current:()=>boolean):Promise<boolean>{
  if(disposed)return false;await nextTick();await mountedReady;if(!display||disposed||!current())return false;
  const previous=snapshot;
  providerResponses.invalidate();if(linkPort&&display.paintedSnapshot()!==value)closeLinks(false);linkCache.clear();snapshot=value;await display.apply(value);
  if(disposed||snapshot!==value)return false;
  if(!current()){images?.clear();return false;}
  images?.update(value);
  if(previous&&previous.header.run_id!==value.header.run_id)scheduleFit();
  if(!painted.value){painted.value=true;if(term){term.options.disableStdin=!props.enabled;if(term.textarea)term.textarea.tabIndex=props.enabled?0:-1;}scheduleFit();}
  return true;
}
function focus(){if(painted.value&&!props.blocked)term?.focus();}
function selectAll(){if(!painted.value)return;term?.selectAll();focus();}
defineExpose({apply,focus,fit,copy,selectAll,ready:painted});
onMounted(async()=>{
  try {await Promise.race([document.fonts.load('14px "Sodashitsu Nerd Symbols"','\ue0b0'),new Promise(resolve=>setTimeout(resolve,500))]);}catch{/* system monospace remains usable */}
  if(disposed||!host.value){markReady();return;}
  term=new Terminal({cols:132,rows:43,scrollback:5000,allowProposedApi:true,disableStdin:true,fontFamily:'"Sodashitsu Nerd Symbols", monospace',fontSize:14,lineHeight:1.15,allowTransparency:false,convertEol:false,altClickMovesCursor:false,logLevel:'off',screenReaderMode:true,
    linkHandler:{activate:(event,uri)=>{const url=safeLink(uri);if(url&&(event.ctrlKey||event.metaKey))window.open(url,'_blank','noopener,noreferrer');}},
  });
  term.open(host.value);display=new NativeDisplay(term);
  searchAddon=new DirectSearchAddon();term.loadAddon(searchAddon);
  const provider=term.registerLinkProvider({provideLinks(row,callback){
    providerResponses.provide(callback,async()=>{
      const paint=display?.paintedSnapshot(),port=paint&&props.terminalFiles?.(paint.header.run_id);if(!paint||!port||!props.enabled||props.blocked||linkDialog.value?.open)return undefined;
      const items=await lookup(row-1,port,paint);
      if(!port.current()||display?.paintedSnapshot()!==paint||!props.enabled||props.blocked)return undefined;
      return items.filter(({link})=>link.range.start.y<=row-1&&link.range.end.y>=row-1).map(({link})=>({
        text:link.label,range:{start:{x:link.range.start.x+1,y:link.range.start.y+1},end:{x:link.range.end.x,y:link.range.end.y+1}},
        activate(event:MouseEvent){if((event.ctrlKey||event.metaKey)&&port.current()&&display?.paintedSnapshot()===paint)void openLinks(row-1,link);}
      }));
    });
  }});handlers.push(()=>provider.dispose());markReady();term.textarea?.setAttribute('aria-label','端末への入力');if(term.textarea)term.textarea.tabIndex=-1;
  images=new TerminalImages(term, value=>!disposed&&display?.paintedSnapshot()===value);
  const scroll=term.onScroll(images.refresh),selection=term.onSelectionChange(images.refresh),rendered=term.onRender(images.refresh);
  handlers.push(()=>scroll.dispose(),()=>selection.dispose(),()=>rendered.dispose());
  term.attachCustomKeyEventHandler(event=>{
    const press=clipboardKeyPress(document,event);
    if(press&&press.scope!==clipboardScope.signal){
      event.preventDefault();event.stopPropagation();return false;
    }
    if(props.blocked||disposed)return false;
    if(composition||event.isComposing)return false;
    if(event.ctrlKey&&event.shiftKey&&event.code==='KeyF'){if(event.type==='keydown'){event.preventDefault();event.stopPropagation();openSearch();}return false;}
    if(event.ctrlKey&&event.shiftKey&&event.code==='Space'){if(event.type==='keydown'){event.preventDefault();event.stopPropagation();if(copyMode.value)exitCopyMode();else enterCopyMode();}return false;}
    if(copyMode.value){handleCopyModeKey(event);return false;}
    if(event.ctrlKey&&event.shiftKey&&event.code==='KeyM') {if(event.type==='keydown'){event.preventDefault();emit('escapeUI');}return false;}
    if(event.ctrlKey&&event.shiftKey&&event.code==='KeyC'){event.preventDefault();if(event.type==='keydown')void copy();return false;}
    if(event.metaKey&&event.code==='KeyA'){event.preventDefault();if(event.type==='keydown')term?.selectAll();return false;}
    // Browser paste/copy events retain the platform's own clipboard gesture.
    if(event.ctrlKey&&event.shiftKey&&event.code==='KeyV'||event.metaKey&&['KeyC','KeyV'].includes(event.code))return false;
    if(!allowed())return false;
    if(!snapshot)return false;
    const encoded=kittyKey(event,snapshot.header.input,layout);
    const imageChord=event.code==='KeyV'&&event.ctrlKey&&!event.shiftKey&&!event.altKey&&!event.metaKey&&event.key.toLowerCase()==='v';
    if(press&&(event.type==='keyup'||imageChord)){
      const bytes=encoded??(event.type==='keydown'?'\x16':'');
      event.preventDefault();event.stopPropagation();
      if(bytes){
        emit('input',new TextEncoder().encode(bytes),event.type==='keyup'?press.acceptsRelease:press.acceptsFallback);
      }
      return false;
    }
    if(press)press.ordinaryRepeat=true;
    if(props.clipboardImages&&event.type==='keydown'&&imageChord&&typeof navigator.clipboard?.read==='function'){
      event.preventDefault();event.stopPropagation();
      const pressed=beginClipboardKey(document,clipboardScope.signal);
      clipboardImage(readClipboardImage,encoded??'\x16',()=>{pressed.fallback=true;});
      return false;
    }
    if(encoded===null)return true;
    event.preventDefault();event.stopPropagation();if(encoded)send(encoded);return false;
  });
  const data=term.onData(value=>{if(!snapshot)return;if(compositionFinishing)compositionFinishing=false;if(!composition&&!/[\x00-\x1f\x7f-\x9f]/u.test(value))keyTextSent=value;if((value==='\x1b[I'||value==='\x1b[O')&&props.enabled&&!props.blocked){if(picker||restoringPickerFocus||document.activeElement===fileButton.value||document.activeElement===cancelButton.value)return;emit('input',new TextEncoder().encode(value));return;}send(textInput(value,snapshot.header.input));});
  const binary=term.onBinary(value=>{if(allowed())emit('input',Uint8Array.from(value,c=>c.charCodeAt(0)&255));});
  handlers.push(()=>data.dispose(),()=>binary.dispose());
  // xterm's screen-reader mode leaves text-only input events to the host. Its key
  // and composition handlers still own those paths; consume only the remaining commit.
  listen(host.value,'keydown',()=>{keyTextSent=null;compositionFinishing=false;},true);
  listen(host.value,'keyup',()=>{keyTextSent=null;},true);
  listen(host.value,'input',event=>{
    if(!(event instanceof InputEvent))return;
    if(event.target!==term?.textarea||!allowed()||composition||compositionFinishing||event.isComposing||event.inputType!=='insertText'||!event.data||!snapshot)return;
    if(event.data!==keyTextSent)send(textInput(event.data,snapshot.header.input));
    keyTextSent=null;
  },true);
  listen(host.value,'compositionstart',()=>{composition=true;},true);listen(host.value,'compositionend',event=>{composition=false;compositionFinishing=event.data.length>0;},true);
  listen(host.value,'focusout',event=>{
    resetClipboard();
    if(event.target===term?.textarea && event.relatedTarget!==cancelButton.value&&!linkDialog.value?.contains(event.relatedTarget as Node))resetFileDrop();
  });
  window.addEventListener('blur',pickerBlur);window.addEventListener('focus',pickerFocus);
  const visibility=()=>{if(document.visibilityState!=='visible'){invalidatePicker();resetFileDrop();}};
  const outside=(event:Event)=>{if(event.type==='focusin')focusRevision++;if(picker && event.isTrusted && event.target!==fileButton.value && event.target!==picker.input)invalidatePicker();if(event.type==='focusin'&&fileCancel&&event.target!==term?.textarea&&event.target!==cancelButton.value&&!linkDialog.value?.contains(event.target as Node)){resetFileDrop();fileCancel=null;fileState.value='入力先が変わったため送信を中止しました。';}};
  const linkPreference=()=>closeLinks(false);window.addEventListener(terminalFileLocalityChanged,linkPreference);window.addEventListener('storage',linkPreference);
  const linkFocus=(event:FocusEvent)=>{if(linkDialog.value?.open&&!linkDialog.value.contains(event.target as Node))closeLinks(false);};document.addEventListener('focusin',linkFocus,true);
  document.addEventListener('visibilitychange',visibility);document.addEventListener('pointerdown',outside,true);document.addEventListener('keydown',outside,true);document.addEventListener('focusin',outside,true);const pagehide=()=>{invalidatePicker();resetFileDrop();};window.addEventListener('pagehide',pagehide);
  handlers.push(()=>{window.removeEventListener('blur',pickerBlur);window.removeEventListener('focus',pickerFocus);window.removeEventListener(terminalFileLocalityChanged,linkPreference);window.removeEventListener('storage',linkPreference);document.removeEventListener('focusin',linkFocus,true);document.removeEventListener('visibilitychange',visibility);document.removeEventListener('pointerdown',outside,true);document.removeEventListener('keydown',outside,true);document.removeEventListener('focusin',outside,true);window.removeEventListener('pagehide',pagehide);});
  listen(host.value,'dragover',event=>{
    if(!canDrop(event)||!event.dataTransfer)return;
    event.preventDefault();event.dataTransfer.dropEffect='copy';
  },true);
  listen(host.value,'drop',event=>{
    if(!canDrop(event)||!event.dataTransfer||!snapshot)return;
    const beganAt=performance.now(), locality=readTerminalFileLocality(), result=readTerminalDrop(event.dataTransfer);
    if('code' in result){if(result.code!=='dropped_file_invalid'){event.preventDefault();emit('notice',result.code);}return;}
    event.preventDefault();event.stopPropagation();submitFiles(result.files,beganAt,undefined,result.fileUris,locality);
  },true);
  const nativePaste = (event: Event) => {
    if (!(event instanceof CustomEvent) || event.target !== term?.textarea ||
        !props.clipboardImages || !allowed() || !snapshot || composition || compositionFinishing) return;
    const id = nativeClipboardRequestId(event.detail);
    if (!id) return;
    clipboardImage(signal => {
      if (signal.aborted) return Promise.resolve(null);
      event.preventDefault();
      return readNativeClipboardImage(document, id, signal);
    });
  };
  const nativeTarget = host.value;
  nativeTarget.addEventListener(nativeClipboardStart, nativePaste);
  handlers.push(() => nativeTarget.removeEventListener(nativeClipboardStart, nativePaste));
  listen(host.value,'copy',event=>{if(!term?.hasSelection())return;event.clipboardData?.setData('text/plain',display?.selectionText()??'');event.preventDefault();event.stopPropagation();},true);
  listen(host.value,'paste',event=>{
    const data=event.clipboardData;
    if(!allowed()||!snapshot||!data)return;
    if(composition||compositionFinishing){event.stopPropagation();return;}
    event.preventDefault();event.stopPropagation();
    const text=data.getData('text/plain');
    if(text){send(pasteInput(text,snapshot.header.input));return;}
    if(!props.clipboardImages)return;
    const image=imageFromPaste(data);
    if(image)clipboardImage(async()=>image);
  },true);
  const mouse=(event:MouseEvent|WheelEvent)=>{
    if((event.ctrlKey||event.metaKey)&&event.type!=='wheel'&&term&&display&&host.value){
      const paint=display.paintedSnapshot(),rect=host.value.querySelector('.xterm-screen')?.getBoundingClientRect();
      if(paint&&rect){const x=Math.floor((event.clientX-rect.left)/(rect.width/term.cols)),y=Math.floor((event.clientY-rect.top)/(rect.height/term.rows))+term.buffer.active.viewportY;
        if(fileCandidates(paint,y).candidates.some(({range})=>(y>range.start.y||y===range.start.y&&x>=range.start.x)&&(y<range.end.y||y===range.end.y&&x<range.end.x)))return;}
    }
    const input=snapshot?.header.input;if(!input?.mouse_utf8||input.mouse_sgr||event.shiftKey||!props.enabled||props.blocked)return;
    const active=input.mouse_click||input.mouse_drag||input.mouse_motion;if(!active)return;
    if(event.type==='mousemove'&&!input.mouse_motion&&(!input.mouse_drag||!event.buttons))return;
    const screen=host.value?.querySelector('.xterm-screen')?.getBoundingClientRect();if(!screen||!term)return;
    const x=Math.floor((event.clientX-screen.left)/(screen.width/term.cols))+1,y=Math.floor((event.clientY-screen.top)/(screen.height/term.rows))+1;
    if(x<1||y<1||x>term.cols||y>term.rows)return;
    let button=event.type==='wheel'?((event as WheelEvent).deltaY<0?64:65):event.type==='mouseup'?3:event.type==='mousemove'?(event.buttons&1?0:event.buttons&4?1:event.buttons&2?2:3)+32:event.button===1?1:event.button===2?2:0;
    button|=(event.altKey?8:0)|(event.ctrlKey?16:0);
    event.preventDefault();event.stopPropagation();focus();emit('input',utf8Mouse(button,x,y));
  };
  for(const name of ['mousedown','mouseup','mousemove','wheel'] as const)listen(host.value,name,mouse,true);
  observer=new ResizeObserver(()=>{scheduleFit();images?.refresh();});observer.observe(host.value);const screen=host.value.querySelector('.xterm-screen');if(screen)observer.observe(screen);window.addEventListener('focus',scheduleFit);handlers.push(()=>window.removeEventListener('focus',scheduleFit));
  const keyboard=(navigator as Navigator&{keyboard?:{getLayoutMap:()=>Promise<ReadonlyMap<string,string>>}}).keyboard;
  void keyboard?.getLayoutMap().then(value=>{layout=value;}).catch(()=>{});
  if(snapshot)await display.apply(snapshot);
});
watch(()=>props.enabled,enabled=>{if(enabled)scheduleFit();if(!enabled){closeLinks(false);invalidatePicker();resetFileDrop();}if(term){term.options.disableStdin=!enabled||!painted.value;if(term.textarea)term.textarea.tabIndex=enabled&&painted.value?0:-1;}});
watch(()=>props.resizable,enabled=>{if(enabled)scheduleFit();});
watch(()=>props.blocked,blocked=>{if(blocked){closeLinks(false);invalidatePicker();resetClipboard();resetFileDrop();}else scheduleFit();});
onBeforeUnmount(()=>{closeLinks(false);disposed=true;invalidatePicker();clipboardScope.abort();fileDropScope.abort();markReady();clearTimeout(timer);observer?.disconnect();for(const remove of handlers)remove();images?.clear();images=null;searchAddon?.dispose();searchAddon=null;display?.dispose();term?.dispose();term=null;});
</script>
<template><div class="terminal-transfer-wrap"><div v-if="fileUnsupported" class="terminal-file-controls" role="status">接続先はファイル送信に対応していません。</div><div v-if="droppedFiles" class="terminal-file-controls"><button ref="fileButton" class="quiet" :disabled="!enabled || blocked || !painted || !!fileCancel" @click="openPicker">ファイルを選ぶ</button><button v-if="fileCancel" ref="cancelButton" class="quiet" @click="cancelFile">送信を取り消す</button><span role="status">{{ fileState }}（最大8件・合計256 MiB）</span><button type="button" class="quiet" :disabled="!enabled || blocked || !painted" title="端末内を検索 (Ctrl+Shift+F)" @click="searchOpen ? closeSearch() : openSearch()">検索</button><button type="button" class="quiet" :disabled="!enabled || blocked || !painted" title="キーボード選択・コピーモード (Ctrl+Shift+Space)" @click="copyMode ? exitCopyMode() : enterCopyMode()">{{ copyMode ? 'コピー解除' : 'コピーモード' }}</button></div><div v-if="copyMode" class="terminal-copy-banner" role="status"><strong>COPY MODE</strong><span>行 {{ copyCursor.row + 1 }} 列 {{ copyCursor.col + 1 }}</span><span>{{ copyAnchor ? '選択中' : '移動中' }}</span><span class="hint">hjkl/矢印:移動 · v/Space:選択 · /:検索 · y/Enter:コピー · Esc/q:終了</span><button type="button" class="quiet" @click="exitCopyMode()">終了</button></div><div v-if="searchOpen" class="terminal-search-bar" role="search" @keydown.stop><input ref="searchInput" v-model="searchQuery" type="search" placeholder="端末内を検索..." aria-label="端末内を検索" @input="runSearch(1)" @keydown="onSearchKeydown" /><button type="button" class="quiet" @click="runSearch(-1)">前へ</button><button type="button" class="quiet" @click="runSearch(1)">次へ</button><span v-if="searchNotFound" class="not-found">一致なし</span><button type="button" class="quiet" @click="closeSearch()">×</button></div><button v-if="terminalFiles" class="quiet" :disabled="!enabled || blocked || !painted" @click="openVisibleLinks">ファイルリンク</button><dialog ref="linkDialog" aria-label="ファイルリンク" @cancel.prevent="closeLinks()" @keydown="linkKeyboard" @paste.stop @wheel.stop><h2>ファイルリンク</h2><label>候補 <select ref="linkSelect" v-model.number="linkIndex" :disabled="!linkItems.length || linkBusy"><option v-for="(item,index) in linkItems" :key="index" :value="index">{{item.link.label}}</option></select></label><p v-if="linkMode==='download' && linkItems[linkIndex]?.result.kind==='directory'">別のマシンのフォルダーは取得できません。</p><p role="status">{{linkMessage}}</p><button type="button" :disabled="linkBusy || linkTried || !linkItems.length || linkMode==='download' && linkItems[linkIndex]?.result.kind==='directory'" @click="performLink">{{linkMode==='open'?'開く':'ダウンロード'}}</button><button type="button" class="quiet" @click="closeLinks()">{{linkBusy?'取り消す':'閉じる'}}</button></dialog><div ref="host" :aria-busy="!painted" class="terminal-host" aria-label="端末の出力と入力" /></div></template>
<style scoped>.terminal-transfer-wrap{display:flex;flex:1;min-height:0;min-width:0;flex-direction:column}.terminal-file-controls{display:flex;align-items:center;gap:8px;font-size:11px;flex-wrap:wrap}.terminal-file-controls button{padding:3px 7px}.terminal-copy-banner,.terminal-search-bar{display:flex;align-items:center;gap:8px;padding:4px 8px;font-size:11px;background:var(--surface,rgba(30,48,71,.92));border-bottom:1px solid var(--border,rgba(134,155,180,.35))}.terminal-copy-banner strong{color:var(--accent,#f5c451)}.terminal-copy-banner .hint{opacity:.8;margin-left:auto}.terminal-search-bar input{flex:1;min-width:120px;max-width:260px;padding:2px 6px;font-size:12px}.terminal-search-bar .not-found{color:#ff7b72}</style>
