import type { InputGate, KeyboardEventLike, KeyInput } from '@sodashitsu/client-core';
import type { DirectTerminal as Terminal } from '../src/direct-terminal';
import type { TerminalRegistry } from '../adopted/packages/web/src/term/TerminalRegistry';
import { readClipboardForPaste } from '../adopted/packages/web/src/term/clipboard';
import { beginClipboardKey, clipboardKeyPress, nativeClipboardRequestId, readClipboardImage, readNativeClipboardImage } from '../src/clipboard-image';
import { kittyKey } from '../src/keyboard';
import type { Client } from '../src/client';
import type { Snapshot } from '../src/protocol';
import { droppedFileMessage, hasFileUri, readTerminalDrop } from '../src/dropped-file';
import type { DropPayload } from '../adopted/packages/web/src/term/FileTransfer';
import { TerminalFileError, type Locality } from '../src/terminal-file-api';
import type { Candidate, ResolveResult, TerminalFilePort } from '../src/terminal-file-api';
import type { ResolvedFile } from '@sodashitsu/protocol';

/** Source key and paste handling, backed by the native client's single input FIFO. */
export class NativeImageInput {
  private readonly scopes = new Set<AbortController>();
  private generation = 0;
  private readonly pressOwners = new WeakMap<object,{pane:string;term:Terminal;current:()=>boolean;fallback:string;ctrl:boolean;alt:boolean;shift:boolean;meta:boolean}>();
  constructor(private readonly client:Client, private readonly registry:()=>TerminalRegistry,
    private readonly gate:InputGate, private readonly painted:(pane:string)=>Snapshot|null,
    private readonly allowed:(pane:string)=>boolean) {}

  private owner(pane:string) {
    const registry=this.registry(),entry=registry.get(pane), snapshot=this.painted(pane), run=snapshot?.header.run_id;
    if(!entry || !snapshot || !run || !registry.isVisible(pane) || this.gate.blocksTransfer(pane) ||
      !this.allowed(pane) || document.activeElement!==entry.term.textarea || !this.client.canResize(pane,run))return null;
    const epoch=this.client.appGeneration, connection=this.client.connectionId, generation=this.generation;
    return {entry,run,snapshot,current:()=>this.generation===generation && this.client.appGeneration===epoch && this.client.connectionId===connection &&
      registry.get(pane)===entry && registry.isVisible(pane) && this.allowed(pane) &&
      !this.gate.blocksTransfer(pane) && document.activeElement===entry.term.textarea && this.client.canResize(pane,run)};
  }
  private submit(pane:string,read:(signal:AbortSignal)=>Promise<Blob|{kind:'text';text:string}|null>,fallback?:string,waitForPermission?:true):boolean {
    const owner=this.owner(pane);if(!owner)return false;
    const scope=new AbortController();this.scopes.add(scope);
    const blur=()=>scope.abort();
    owner.entry.term.textarea?.addEventListener('blur',blur,{once:true,signal:scope.signal});
    try {
      this.client.inputClipboardImage(pane,{read,fallback,waitForPermission,scope:scope.signal,onFinished:()=>{
        owner.entry.term.textarea?.removeEventListener('blur',blur);this.scopes.delete(scope);
      },modes:()=>{
        const snapshot=this.painted(pane);return owner.current()&&snapshot?.header.run_id===owner.run?snapshot.header.input:null;
      }});
      return true;
    }catch(error){this.scopes.delete(scope);scope.abort();this.client.report(error);return false;}
  }
  fromKey(pane:string,fallback:string|null,event?:KeyboardEventLike,applied?:KeyInput):void {
    if(!event||fallback===null){this.submit(pane,readClipboardImage,fallback??undefined);return;}
    const owner=this.owner(pane);if(!owner)return;
    const scope=new AbortController(),press=beginClipboardKey(document,scope.signal,event.code);
    this.pressOwners.set(press,{pane,term:owner.entry.term,current:owner.current,fallback,ctrl:applied?.ctrl??event.ctrlKey,alt:applied?.alt??event.altKey,shift:applied?.shift??event.shiftKey,meta:applied?.meta??event.metaKey});
    this.scopes.add(scope);
    const physical=event as unknown as KeyboardEvent;
    const key={key:event.key,code:event.code,type:event.type,location:physical.location,repeat:!!event.repeat,isComposing:event.isComposing,
      ctrlKey:applied?.ctrl??event.ctrlKey,altKey:applied?.alt??event.altKey,shiftKey:applied?.shift??event.shiftKey,metaKey:applied?.meta??event.metaKey,
      getModifierState:(name:string)=>event.getModifierState?.(name)??false};
    const encoded=kittyKey(key,owner.snapshot.header.input)??fallback;
    try {this.client.inputClipboardImage(pane,{read:readClipboardImage,fallback:encoded,onFallback:()=>{press.fallback=true;},
      onFinished:()=>this.scopes.delete(scope),scope:scope.signal,modes:()=>{
        const snapshot=this.painted(pane);return owner.current()&&snapshot?.header.run_id===owner.run?snapshot.header.input:null;
      }});
    }catch(error){this.scopes.delete(scope);scope.abort();this.client.report(error);}
  }
  keyEvent(pane:string,event:KeyboardEventLike,term:Terminal):boolean {
    if(event.type!=='keyup'&&!(event.type==='keydown'&&event.repeat))return false;
    const press=clipboardKeyPress(document,event as unknown as KeyboardEvent);if(!press)return false;
    const owner=this.pressOwners.get(press);if(!owner||owner.pane!==pane||owner.term!==term||!owner.current())return true;
    const snapshot=this.painted(pane);if(!snapshot)return true;
    if(event.type==='keydown'&&(event.ctrlKey!==owner.ctrl||event.altKey!==owner.alt||event.shiftKey!==owner.shift||event.metaKey!==owner.meta)) {
      const ordinary=kittyKey(event as unknown as KeyboardEvent,snapshot.header.input);if(ordinary===null)return false;
      if(ordinary)try{this.client.input(pane,new TextEncoder().encode(ordinary),owner.current);press.ordinaryRepeat=true;}catch(error){this.client.report(error);}
      return true;
    }
    const bytes=kittyKey(event as unknown as KeyboardEvent,snapshot.header.input)??(event.type==='keydown'?owner.fallback:'');
    if(bytes)try{this.client.input(pane,new TextEncoder().encode(bytes),()=>owner.current()&&(event.type==='keyup'?press.acceptsRelease():press.acceptsFallback()));}catch(error){this.client.report(error);}
    return true;
  }
  pasteBlob(pane:string,blob:Blob):void { this.submit(pane,async()=>blob); }
  pasteClipboard(pane:string):void {
    if(this.allowed(pane)&&this.client.activePaneId===pane&&!this.gate.blocksTransfer(pane))this.registry().focus(pane);
    this.submit(pane,async signal=>{
      const value=await readClipboardForPaste();
      if(signal.aborted||!value)return null;
      return value.kind==='text'?value:value.blob;
    },undefined,true);
  }
  nativePaste(event:Event):void {
    if(!(event instanceof CustomEvent))return;
    const id=nativeClipboardRequestId(event.detail);if(!id)return;
    const pane=this.selectedForEvent(event.target);if(!pane)return;
    if(this.submit(pane,signal=>readNativeClipboardImage(document,id,signal)))event.preventDefault();
  }
  private selectedForEvent(target:EventTarget|null):string|null {
    const textarea=target instanceof HTMLElement?target:null;
    if(!textarea||document.activeElement!==textarea)return null;
    const frame=textarea.closest<HTMLElement>('[data-pane-id]');return frame?.dataset.paneId??null;
  }
  resetForMachineSwitch():void { this.generation++;for(const scope of this.scopes)scope.abort();this.scopes.clear(); }
}

const MAX_FOLDER_FILES = 500;
const MAX_FOLDER_FILE_BYTES = 50 * 1024 * 1024;
const MAX_FOLDER_TOTAL_BYTES = 256 * 1024 * 1024;

function encodeRelPathBase64Url(relPath: string): string {
  const bytes = new TextEncoder().encode(relPath);
  let bin = '';
  for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]!);
  return btoa(bin).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '');
}

function quoteShellPath(p: string): string {
  if (/^[A-Za-z]:\\/.test(p)) return `'${p.replaceAll("'", "''")}'`;
  return `'${p.replaceAll("'", "'\\''")}'`;
}

function readAllDirEntries(reader: FileSystemDirectoryReader): Promise<FileSystemEntry[]> {
  return new Promise((resolve, reject) => {
    const out: FileSystemEntry[] = [];
    const step = () => {
      reader.readEntries((batch) => {
        if (!batch.length) { resolve(out); return; }
        out.push(...batch);
        step();
      }, reject);
    };
    step();
  });
}

function readFileEntry(entry: FileSystemFileEntry): Promise<File> {
  return new Promise((resolve, reject) => entry.file(resolve, reject));
}

async function collectDroppedEntries(
  entries: FileSystemEntry[],
): Promise<{ items: { relPath: string; file: File | null }[]; rootNames: string[]; totalBytes: number }> {
  const items: { relPath: string; file: File | null }[] = [];
  const rootNames: string[] = [];
  let totalBytes = 0;

  async function walk(entry: FileSystemEntry, prefix: string): Promise<void> {
    const name = entry.name.replaceAll('/', '_').replaceAll('\\', '_');
    const relPath = prefix ? `${prefix}/${name}` : name;
    if (entry.isDirectory) {
      const dir = entry as FileSystemDirectoryEntry;
      const children = await readAllDirEntries(dir.createReader());
      if (!children.length) {
        items.push({ relPath: `${relPath}/`, file: null });
      } else {
        for (const child of children) {
          if (items.length >= MAX_FOLDER_FILES) throw new Error('dropped_folder_too_many');
          await walk(child, relPath);
        }
      }
    } else if (entry.isFile) {
      const file = await readFileEntry(entry as FileSystemFileEntry);
      if (file.size > MAX_FOLDER_FILE_BYTES) throw new Error('dropped_file_limit');
      totalBytes += file.size;
      if (totalBytes > MAX_FOLDER_TOTAL_BYTES) throw new Error('dropped_file_limit');
      items.push({ relPath, file });
    }
  }

  for (const entry of entries) {
    const rootName = entry.name.replaceAll('/', '_').replaceAll('\\', '_');
    if (rootName && !rootNames.includes(rootName)) rootNames.push(rootName);
    await walk(entry, '');
  }
  return { items, rootNames, totalBytes };
}

/** Keeps source drag interaction; transfer ownership and ordering remain in Client. */
export class NativeFileInput {
  private scopes=new Set<AbortController>();
  private waiters=new Set<()=>void>();
  private readonly links=new WeakMap<ResolvedFile,{port:TerminalFilePort;candidate:Candidate;result:Exclude<ResolveResult,{kind:'unavailable'}>;current:()=>boolean}>();
  constructor(private readonly client:Client,private readonly registry:()=>TerminalRegistry,private readonly gate:InputGate,
    private readonly painted:(pane:string)=>Snapshot|null,private readonly allowed:(pane:string)=>boolean,
    private readonly locality:()=>Locality,private readonly refresh:()=>void,private readonly toast:(message:string)=>void) {}
  viewSettled():void { for(const waiter of this.waiters)waiter(); }
  onOpened():void { /* Native TerminalFilePort reads current capabilities when used. */ }
  resetForMachineSwitch():void {for(const scope of this.scopes)scope.abort();this.scopes.clear();for(const waiter of this.waiters)waiter();}
  drop(pane:string,payload:DropPayload):void {
    if(payload.files.length||payload.uris.length) { this.toast('ファイルの内容を確認できません。');return; }
    if(payload.text)this.text(pane,payload.text);
  }
  dropTransfer(pane:string,transfer:DataTransfer):void {
    const file=Array.from(transfer.types).includes('Files')||hasFileUri(transfer);
    if(!file){const text=transfer.getData('text/plain');if(text)this.text(pane,text);return;}
    // Synchronously capture FileSystemEntry handles before DataTransfer clears.
    const rawItems = Array.from(transfer.items ?? []).filter(item => item.kind === 'file');
    const entries: FileSystemEntry[] = [];
    let hasDirectory = false;
    for (const item of rawItems) {
      try {
        const entry = item.webkitGetAsEntry?.();
        if (entry) {
          entries.push(entry);
          if (entry.isDirectory) hasDirectory = true;
        }
      } catch { /* ignore */ }
    }
    if (hasDirectory && entries.length > 0) {
      void this.dropFolderEntries(pane, entries);
      return;
    }
    const result=readTerminalDrop(transfer);
    if('code' in result){this.toast(droppedFileMessage(result.code)??'ファイルを受け付けられませんでした。');return;}
    const registry=this.registry(),entry=registry.get(pane),status=this.client.statuses.get(pane),run=status?.status==='running'?status.run_id:null;
    if(!entry||!run||!registry.isVisible(pane)||!this.allowed(pane)||this.gate.blocksTransfer(pane))return;
    const epoch=this.client.appGeneration,connection=this.client.connectionId,scope=new AbortController(),beganAt=performance.now();
    this.scopes.add(scope);registry.focus(pane);
    const textarea=entry.term.textarea;
    if(!textarea||document.activeElement!==textarea){this.scopes.delete(scope);scope.abort();return;}
    const blur=()=>scope.abort();textarea.addEventListener('blur',blur,{once:true});
    scope.signal.addEventListener('abort',()=>textarea.removeEventListener('blur',blur),{once:true});
    const current=()=>!scope.signal.aborted&&this.client.appGeneration===epoch&&this.client.connectionId===connection&&
      registry.get(pane)===entry&&registry.isVisible(pane)&&this.allowed(pane)&&!this.gate.blocksTransfer(pane)&&
      document.activeElement===textarea&&this.client.statuses.get(pane)?.run_id===run&&this.client.statuses.get(pane)?.status==='running';
    const admit=()=>{
      if(!current()||this.client.activePaneId!==pane||!this.client.canResize(pane,run))return false;
      try { this.client.inputDroppedFile(pane,{...result,run,beganAt,scope:scope.signal,locality:this.locality(),
        modes:()=>current()&&this.client.activePaneId===pane?this.painted(pane)?.header.input??null:null,
        onFinished:()=>{this.scopes.delete(scope);textarea.removeEventListener('blur',blur);}}); }
      catch(error){this.scopes.delete(scope);scope.abort();this.client.report(error);}
      return true;
    };
    if(admit())return;
    let timer:ReturnType<typeof setTimeout>;
    const stop=()=>{clearTimeout(timer);this.waiters.delete(check);};
    const check=()=>{if(!current()){stop();this.scopes.delete(scope);scope.abort();return;}if(admit())stop();};
    this.waiters.add(check);scope.signal.addEventListener('abort',stop,{once:true});
    timer=setTimeout(()=>{stop();this.scopes.delete(scope);scope.abort();this.toast('入力先の端末を確認できませんでした。');},20000);
    this.refresh();check();
  }
  private async dropFolderEntries(pane: string, entries: FileSystemEntry[]): Promise<void> {
    const registry = this.registry(), entry = registry.get(pane);
    const status = this.client.statuses.get(pane), run = status?.status === 'running' ? status.run_id : null;
    if (!entry || !run || !registry.isVisible(pane) || !this.allowed(pane) || this.gate.blocksTransfer(pane)) return;
    try {
      const collected = await collectDroppedEntries(entries);
      if (!collected.items.length) {
        this.toast('フォルダ内にアップロード可能なファイルが見つかりませんでした。');
        return;
      }
      const dropId = typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
        ? crypto.randomUUID()
        : `${Date.now().toString(16)}-0000-4000-8000-${Math.random().toString(16).slice(2, 14).padEnd(12, '0')}`;
      this.toast(`フォルダをアップロード中... (0/${collected.items.length})`);
      const rootPaths = new Map<string, string>();
      let uploaded = 0;
      for (const item of collected.items) {
        const res = await fetch(`/api/v1/panes/${encodeURIComponent(pane)}/dropped-folder`, {
          method: 'POST',
          credentials: 'same-origin',
          headers: {
            'x-soda-drop-id': dropId,
            'x-soda-rel-path': encodeRelPathBase64Url(item.relPath),
          },
          body: item.file ?? new Uint8Array(0),
        });
        if (!res.ok) {
          if (res.status === 413) throw new Error('dropped_file_limit');
          throw new Error(`upload_failed_${res.status}`);
        }
        const json = await res.json() as { folderPath?: string; filePath?: string };
        const topName = item.relPath.split('/')[0] ?? '';
        if (topName && !rootPaths.has(topName)) {
          const isTopDir = entries.some(e => e.isDirectory && e.name.replaceAll('/', '_').replaceAll('\\', '_') === topName);
          const p = isTopDir ? json.folderPath : json.filePath;
          if (p) rootPaths.set(topName, p);
        }
        uploaded++;
      }
      const paths = collected.rootNames
        .map(n => rootPaths.get(n))
        .filter((p): p is string => !!p);
      if (paths.length) {
        const pasted = paths.map(quoteShellPath).join(' ') + ' ';
        this.text(pane, pasted);
        this.toast(`フォルダをアップロードしました（${uploaded}件）`);
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : '';
      if (msg === 'dropped_folder_too_many') {
        this.toast(`フォルダ内のファイル数が上限（${MAX_FOLDER_FILES}件）を超えています。`);
      } else if (msg === 'dropped_file_limit') {
        this.toast('ファイルサイズが上限を超えています（1ファイル50MB・合計256MBまで）。');
      } else {
        this.toast('フォルダのアップロードに失敗しました。');
      }
    }
  }
  private text(pane:string,text:string):void {
    const registry=this.registry(),entry=registry.get(pane),status=this.client.statuses.get(pane),run=status?.status==='running'?status.run_id:null;
    if(!entry||!run||!registry.isVisible(pane)||!this.allowed(pane)||this.gate.blocksTransfer(pane))return;
    registry.focus(pane);const textarea=entry.term.textarea,scope=new AbortController(),epoch=this.client.appGeneration,connection=this.client.connectionId;
    if(!textarea||document.activeElement!==textarea)return;
    this.scopes.add(scope);textarea.addEventListener('blur',()=>scope.abort(),{once:true,signal:scope.signal});
    const current=()=>!scope.signal.aborted&&this.client.appGeneration===epoch&&this.client.connectionId===connection&&registry.get(pane)===entry&&registry.isVisible(pane)&&this.allowed(pane)&&!this.gate.blocksTransfer(pane)&&document.activeElement===textarea&&this.client.statuses.get(pane)?.run_id===run&&this.client.statuses.get(pane)?.status==='running';
    const paste=()=>{if(!current()||this.client.activePaneId!==pane||!this.client.canResize(pane,run))return false;registry.withPaste(pane,()=>entry.term.paste(text.replaceAll('\x1b','')));this.scopes.delete(scope);scope.abort();return true;};
    if(paste())return;
    let timer:ReturnType<typeof setTimeout>;
    const stop=()=>{clearTimeout(timer);this.waiters.delete(check);this.scopes.delete(scope);};
    const check=()=>{if(!current()){stop();scope.abort();}else if(paste())stop();};
    this.waiters.add(check);scope.signal.addEventListener('abort',stop,{once:true});
    timer=setTimeout(()=>{stop();scope.abort();this.toast('入力先の端末を確認できませんでした。');},20000);this.refresh();check();
  }
  async resolve(pane:string,paths:string[]):Promise<(ResolvedFile|null)[]> {
    const paint=this.painted(pane),run=paint?.header.run_id,port=run?this.client.terminalFiles(pane,run):null;
    if(!paint||!port||!this.allowed(pane)||this.client.activePaneId!==pane)return paths.map(()=>null);
    const current=()=>port.current()&&this.allowed(pane)&&this.painted(pane)===paint;
    const candidates:Candidate[]=paths.map(value=>({kind:'path',value}));
    try {const results:ResolveResult[]=[];for(let i=0;i<candidates.length;i+=8){results.push(...await port.resolve(candidates.slice(i,i+8)));if(!current())return paths.map(()=>null);}
      return results.map((result,index)=>{if(result.kind==='unavailable')return null;
        const file:ResolvedFile={path:result.path,kind:result.kind==='directory'?'dir':'file',size:result.kind==='file'?result.size:0};
        this.links.set(file,{port,candidate:candidates[index]!,result,current});return file;});
    }catch{return paths.map(()=>null);}
  }
  open(file:ResolvedFile):void {const link=this.links.get(file);if(link)void this.openLink(link);}
  openUri(pane:string,uri:string):void {
    const paint=this.painted(pane),run=paint?.header.run_id,port=run?this.client.terminalFiles(pane,run):null;
    if(!paint||!port||!this.allowed(pane)||this.client.activePaneId!==pane)return;
    const current=()=>port.current()&&this.allowed(pane)&&this.painted(pane)===paint;
    const candidate:Candidate={kind:'file_uri',value:uri};
    void port.resolve([candidate]).then(results=>{const result=results[0];if(current()&&result&&result.kind!=='unavailable')return this.openLink({port,candidate,result,current});}).catch(()=>this.toast('ファイルを確認できませんでした。'));
  }
  private async openLink(link:{port:TerminalFilePort;candidate:Candidate;result:Exclude<ResolveResult,{kind:'unavailable'}>;current:()=>boolean}):Promise<void> {
    let action:string|null=null;
    try {if(!link.current())return;const locality=this.locality(), info=locality==='auto'?await link.port.info():null;
      if(!link.current())return;
      let purpose:'open'|'download'=locality==='local'||locality==='auto'&&info?.auto==='local'?'open':'download';
      if(purpose==='download'&&link.result.kind==='directory'){this.toast('フォルダーはダウンロードできません。');return;}
      try { action=(await link.port.prepare(link.candidate,link.result,purpose,locality)).action_id; }
      catch(error) { if(purpose!=='open'||link.result.kind!=='file'||!(error instanceof TerminalFileError)||error.code!=='open_unavailable')throw error;
        purpose='download';action=(await link.port.prepare(link.candidate,link.result,purpose,locality)).action_id; }
      if(!link.current()){void link.port.cancel(action).catch(()=>{});return;}
      if(purpose==='open'){const result=await link.port.open(action,locality);if(link.current())this.toast(result.state==='handed_off'?'開く操作を渡しました。':result.state==='accepted'?'開く操作を受け付けました。':'開く操作の結果を確認してください。');}
      else {const anchor=document.createElement('a');anchor.href=link.port.downloadUrl(action);anchor.rel='noreferrer';anchor.download='';anchor.click();this.toast('ダウンロードを開始しました。保存結果はブラウザーで確認してください。');
        try {const status=await link.port.status(action);if(link.current()&&(status.state==='failed'||status.state==='interrupted'||status.transport?.state==='failed'||status.transport?.state==='interrupted'))this.toast('ファイルの転送が中断されました。');}catch{/* The browser owns the download; its result may still be unknown. */}}
    }catch{if(action)void link.port.cancel(action).catch(()=>{});if(link.current())this.toast('ファイルの操作を確認できませんでした。');}
  }
}
