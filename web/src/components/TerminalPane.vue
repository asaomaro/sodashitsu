<script setup lang="ts">
import { TerminalImages } from '../terminal-images';
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { Terminal } from '@xterm/xterm';
import { NativeDisplay, safeLink } from '../terminal';
import { kittyKey, pasteInput, textInput, utf8Mouse } from '../keyboard';
import { beginClipboardKey, clipboardKeyPress, imageFromPaste, nativeClipboardRequestId, nativeClipboardStart, readClipboardImage, readNativeClipboardImage, type ClipboardImageInput } from '../clipboard-image';
import { fileDrag, fileFocusRestorable, readDroppedFile, validateDroppedFiles, type DroppedFileInput } from '../dropped-file';
import type { Snapshot } from '../protocol';
const props=defineProps<{enabled:boolean;blocked:boolean;resizable:boolean;clipboardImages?:boolean;droppedFiles?:boolean;fileUnsupported?:boolean;fileOwner?:(run:string)=>(()=>boolean)|null}>();
const emit=defineEmits<{input:[Uint8Array,(() => boolean)?];clipboardImage:[ClipboardImageInput];droppedFile:[DroppedFileInput];resize:[number,number,number,number];escapeUI:[];notice:[string]}>();
const host=ref<HTMLElement>(),painted=ref(false);let term:Terminal|null=null,display:NativeDisplay|null=null,snapshot:Snapshot|null=null;
let images:TerminalImages|null=null;
let observer:ResizeObserver|null=null,timer:ReturnType<typeof setTimeout>|undefined,composition=false,disposed=false;
let layout:ReadonlyMap<string,string>|undefined;
let keyTextSent:string|null=null,compositionFinishing=false;
let clipboardScope=new AbortController(),fileDropScope=new AbortController();
const fileButton=ref<HTMLButtonElement>(),cancelButton=ref<HTMLButtonElement>(),fileState=ref('');
type Picker = { input:HTMLInputElement; run:string; started:number; blurred:boolean; returned:boolean; result:File[]|null|undefined; invalid:boolean; owner:()=>boolean; operation:number };
let fileCancel:AbortController|null=null, picker: Picker|null=null, fileOperation=0, focusRevision=0, restoringPickerFocus=false;
const fileOwned=()=>document.activeElement===term?.textarea||document.activeElement===cancelButton.value;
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
function submitFiles(files:File[], beganAt:number, owner?:()=>boolean){
  if(fileCancel){emit('notice','dropped_file_busy');return;}
  if(!snapshot)return;
  const checked=validateDroppedFiles(files);if('code' in checked){emit('notice',checked.code);return;}
  const operation=++fileOperation,run=snapshot.header.run_id;
  let target=owner??props.fileOwner?.(run)??null;
  fileCancel=new AbortController();let admitted=false;
  emit('droppedFile',{files:checked.files,run,beganAt,scope:fileDropScope.signal,cancel:fileCancel.signal,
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
  return !!props.droppedFiles&&painted.value&&!props.blocked&&!disposed&&snapshot!==null&&fileDrag(event.dataTransfer);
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
  if(cols!==snapshot.header.cols||rows!==snapshot.header.rows)emit('resize',cols,rows,Math.min(65535,Math.round(cols*cellWidth)),Math.min(65535,Math.round(rows*cellHeight)));
}
async function copy(){if(!term?.hasSelection())return;try{await navigator.clipboard.writeText(display?.selectionText()??'');}catch{emit('notice','clipboard_unavailable');}}
function scheduleFit(){clearTimeout(timer);timer=setTimeout(fit,150);}
async function apply(value:Snapshot){
  if(disposed)return;await nextTick();await mountedReady;if(!display||disposed)return;
  const first=snapshot===null;snapshot=value;await display.apply(value);
  if(disposed||snapshot!==value)return;
  images?.update(value);
  if(first){painted.value=true;if(term){term.options.disableStdin=!props.enabled;if(term.textarea)term.textarea.tabIndex=props.enabled?0:-1;}scheduleFit();}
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
  term.open(host.value);display=new NativeDisplay(term);markReady();term.textarea?.setAttribute('aria-label','端末への入力');if(term.textarea)term.textarea.tabIndex=-1;
  images=new TerminalImages(term);
  const scroll=term.onScroll(images.refresh),selection=term.onSelectionChange(images.refresh),rendered=term.onRender(images.refresh);
  handlers.push(()=>scroll.dispose(),()=>selection.dispose(),()=>rendered.dispose());
  term.attachCustomKeyEventHandler(event=>{
    const press=clipboardKeyPress(document,event);
    if(press&&press.scope!==clipboardScope.signal){
      event.preventDefault();event.stopPropagation();return false;
    }
    if(props.blocked||disposed)return false;
    if(composition||event.isComposing)return false;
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
    if(event.target===term?.textarea && event.relatedTarget!==cancelButton.value)resetFileDrop();
  });
  window.addEventListener('blur',pickerBlur);window.addEventListener('focus',pickerFocus);
  const visibility=()=>{if(document.visibilityState!=='visible'){invalidatePicker();resetFileDrop();}};
  const outside=(event:Event)=>{if(event.type==='focusin')focusRevision++;if(picker && event.isTrusted && event.target!==fileButton.value && event.target!==picker.input)invalidatePicker();if(event.type==='focusin'&&fileCancel&&event.target!==term?.textarea&&event.target!==cancelButton.value){resetFileDrop();fileCancel=null;fileState.value='入力先が変わったため送信を中止しました。';}};
  document.addEventListener('visibilitychange',visibility);document.addEventListener('pointerdown',outside,true);document.addEventListener('keydown',outside,true);document.addEventListener('focusin',outside,true);const pagehide=()=>{invalidatePicker();resetFileDrop();};window.addEventListener('pagehide',pagehide);
  handlers.push(()=>{window.removeEventListener('blur',pickerBlur);window.removeEventListener('focus',pickerFocus);document.removeEventListener('visibilitychange',visibility);document.removeEventListener('pointerdown',outside,true);document.removeEventListener('keydown',outside,true);document.removeEventListener('focusin',outside,true);window.removeEventListener('pagehide',pagehide);});
  listen(host.value,'dragover',event=>{
    if(!canDrop(event)||!event.dataTransfer)return;
    event.preventDefault();event.dataTransfer.dropEffect='copy';
  },true);
  listen(host.value,'drop',event=>{
    if(!canDrop(event)||!event.dataTransfer||!snapshot)return;
    event.preventDefault();event.stopPropagation();
    const beganAt=performance.now(), result=readDroppedFile(event.dataTransfer);
    if('code' in result){emit('notice',result.code);return;}
    submitFiles(result.files,beganAt);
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
  observer=new ResizeObserver(()=>{scheduleFit();images?.refresh();});observer.observe(host.value);window.addEventListener('focus',scheduleFit);handlers.push(()=>window.removeEventListener('focus',scheduleFit));
  const keyboard=(navigator as Navigator&{keyboard?:{getLayoutMap:()=>Promise<ReadonlyMap<string,string>>}}).keyboard;
  void keyboard?.getLayoutMap().then(value=>{layout=value;}).catch(()=>{});
  if(snapshot)await display.apply(snapshot);
});
watch(()=>props.enabled,enabled=>{if(!enabled){invalidatePicker();resetFileDrop();}if(term){term.options.disableStdin=!enabled||!painted.value;if(term.textarea)term.textarea.tabIndex=enabled&&painted.value?0:-1;}});
watch(()=>props.resizable,enabled=>{if(enabled)scheduleFit();});
watch(()=>props.blocked,blocked=>{if(blocked){invalidatePicker();resetClipboard();resetFileDrop();}else scheduleFit();});
onBeforeUnmount(()=>{disposed=true;invalidatePicker();clipboardScope.abort();fileDropScope.abort();markReady();clearTimeout(timer);observer?.disconnect();for(const remove of handlers)remove();images?.clear();images=null;display?.dispose();term?.dispose();term=null;});
</script>
<template><div class="terminal-transfer-wrap"><div v-if="fileUnsupported" class="terminal-file-controls" role="status">接続先はファイル送信に対応していません。</div><div v-if="droppedFiles" class="terminal-file-controls"><button ref="fileButton" class="quiet" :disabled="!enabled || blocked || !painted || !!fileCancel" @click="openPicker">ファイルを選ぶ</button><button v-if="fileCancel" ref="cancelButton" class="quiet" @click="cancelFile">送信を取り消す</button><span role="status">{{ fileState }}（最大8件・合計256 MiB）</span></div><div ref="host" :aria-busy="!painted" class="terminal-host" aria-label="端末の出力と入力" /></div></template>
<style scoped>.terminal-transfer-wrap{display:flex;flex:1;min-height:0;min-width:0;flex-direction:column}.terminal-file-controls{display:flex;align-items:center;gap:8px;font-size:11px}.terminal-file-controls button{padding:3px 7px}</style>
