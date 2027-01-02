<script setup lang="ts">
import { computed, inject, ref, watch, nextTick, onBeforeUnmount, onMounted } from "vue";
import {
  BUILTIN_WORKSPACE_KEY,
  type BuiltinViewId,
  type WorkspaceToolsResult,
  type WorkspaceToolsParams,
} from "@sodashitsu/protocol";
import GitHistoryGraph from "./GitHistoryGraph.vue";
import { NativeCompositionKey } from "../injection.js";
import { useSessionStore } from "../store/session.js";
import { useWorkspaceToolsStore } from "../store/workspaceTools.js";
const props = defineProps<{
  workspaceId: string;
  tabId: string;
  kind: Exclude<BuiltinViewId, "statusline">;
  targetPaneId?: string | undefined;
  showHeading?: boolean;
  ownerId?: string;
  standalone?: boolean;
}>();
const native = inject(NativeCompositionKey)!;
const client = native.client;
const session = useSessionStore(),
  tools = useWorkspaceToolsStore();
const realm = native.workspaceRealm();
const realmTools = tools.forRealm(realm);
const selection = computed(() => realmTools.forTab(JSON.stringify([props.tabId, props.targetPaneId])));
const mobileSection = ref("files"),
  pathInput = ref("");
const roots = ref<NonNullable<WorkspaceToolsResult["entries"]>>([]),
  children = ref<Record<string, NonNullable<WorkspaceToolsResult["entries"]>>>({}),
  expanded = ref(new Set<string>());
const query = ref(""),
  grep = ref(false),
  caseSensitive = ref(false),
  searching = ref(false),
  searched = ref(false),
  matches = ref<NonNullable<WorkspaceToolsResult["matches"]>>([]),
  truncated = ref(false);
const text = ref(""),
  loaded = ref(""),
  version = ref(""),
  loadedPath = ref(""),
  editing = ref(false),
  busy = ref(false),
  error = ref(""),
  message = ref("");
const composing = ref(false);
const history = ref(""),
  files = ref<NonNullable<WorkspaceToolsResult["files"]>>([]),
  diff = ref(""),
  staged = ref(false),
  diffPath = ref("");
let generation = 0,
  diffRequest = 0;
let saveInFlight = false;
// UI busy belongs to the latest read/save, independently of the authority generation.
let fileBusyRequest = 0;
let loadedProject:string|null=null;
const editorRevision=ref(0);
let mounted=true;
let editorOwner:import('../../../../../src/file-operations').FileOperations|null=null;
const editorLease=native.workspaceEditor(realm,props.workspaceId,props.tabId,props.ownerId ?? '',props.kind,()=>{
  if(loadedPath.value && loadedProject && text.value!==loaded.value)realmTools.drafts[JSON.stringify([props.workspaceId,loadedProject,loadedPath.value])]={text:text.value,loaded:loaded.value,version:version.value};
  const d=editorOwner?.document;
  if(d?.dirty && !(loadedPath.value===d.read.path && loadedProject===d.scope.project_dir && text.value!==loaded.value))realmTools.drafts[JSON.stringify([props.workspaceId,d.scope.project_dir,d.read.path])]={text:d.draft,loaded:d.read.text,version:d.read.version};
  editorRevision.value++;
});
const editor=editorLease.owner;editorOwner=editor;
const editorStatus=computed(()=>{void editorRevision.value;return editor.result;});
const editorCanCheck=computed(()=>{void editorRevision.value;return editor.canCheck;});
const editorWritable=computed(()=>{void editorRevision.value;const d=editor.document;return !!d?.read.writable&&!d.stale&&!editor.locked&&!d.attempted&&!d.external;});
if(editor.document && editor.document.scope.workspace_id===props.workspaceId && editor.document.scope.project_dir===session.workspaces.get(props.workspaceId)?.projectDir){
 const d=editor.document,draft=realmTools.drafts[JSON.stringify([props.workspaceId,d.scope.project_dir,d.read.path])];
 loadedProject=d.scope.project_dir;text.value=draft?.text??d.draft;loaded.value=draft?.loaded??d.read.text;version.value=draft?.version??d.read.version;loadedPath.value=d.read.path;pathInput.value=d.read.path;editing.value=text.value!==loaded.value;
 if(draft && (draft.version!==d.read.version || draft.loaded!==d.read.text)){error.value='ファイルが変更されました。未保存の入力を保持しています';editor.clearDocument();}
 else if(draft && !editor.locked && d.draft!==draft.text)editor.edit(draft.text);
}
async function restoreEditor(){
 const previous=editor.document, project=session.workspaces.get(props.workspaceId)?.projectDir,connection=client.connectionId,epoch=generation;
 if(!previous||!project||!connection||previous.scope.workspace_id!==props.workspaceId||previous.scope.project_dir!==project)return;
 let cancel!:()=>void;const cancelled=new Promise<void>(resolve=>{cancel=resolve;});cancelReads.add(cancel);
 try{
  const scope=await client.fileScope(props.workspaceId,cancelled);
  if(epoch!==generation||!visible.value||client.connectionId!==connection||scope.project_dir!==project)throw new Error('stale-workspace-view');
  editor.sync(scope,editorLease.generation());const stamp=editor.beginRead(previous.read.path);
  const next=await client.fileRead(scope.scope_id,previous.read.path,cancelled);
  if(epoch!==generation||!visible.value||client.connectionId!==connection)throw new Error('stale-workspace-view');
  const saved=editor.result?.receipt?.state==='saved' && editor.result.receipt.version===next.version && next.text===previous.draft;
  if(!saved && (next.version!==previous.read.version||next.text!==previous.read.text)){editor.cancelRead();editor.sync(null,editorLease.generation());error.value='ファイルが変更されました。未保存の入力を保持しています';return;}
  if(!editor.completeRead(stamp,next))return;
  if(saved){loaded.value=next.text;version.value=next.version;if(text.value!==next.text)editor.edit(text.value);}
  else if(previous.draft!==next.text)editor.edit(previous.draft);
 }catch(e){editor.cancelRead();failure(e);}finally{cancelReads.delete(cancel);}
}
function captureOwner(){
 const epoch=generation,project=session.workspaces.get(props.workspaceId)?.projectDir,connection=client.connectionId;
 return ()=>mounted&&visible.value&&!document.hidden&&native.workspaceLocal()&&generation===epoch&&client.connectionId===connection&&!!project&&session.workspaces.get(props.workspaceId)?.projectDir===project&&!!client.state?.snapshot.workspaces.find(w=>w.id===props.workspaceId&&w.project_dir===project)&&(props.standalone===true||!!client.state?.snapshot.workspaces.find(w=>w.id===props.workspaceId&&w.project_dir===project)?.tabs.some(t=>t.id===props.tabId&&(t.views.some(v=>v.id===props.ownerId&&v.extension_key===BUILTIN_WORKSPACE_KEY)||t.panes.some(p=>p.content.kind==='app'&&p.content.binding.id===props.ownerId&&p.content.binding.extension_key===BUILTIN_WORKSPACE_KEY))));
}
async function checkSave(){
 if(!visible.value||document.hidden||!native.workspaceLocal()||!editorCanCheck.value)return;
 const current=captureOwner();if(!current())return;
 try{await editor.check();if(!current())return;const result=editor.result;if(result?.project!==session.workspaces.get(props.workspaceId)?.projectDir)return;if(result?.receipt?.state==='saved'){message.value='保存しました';if(editor.document?.stale)void restoreEditor();}else if(result?.receipt?.state==='failed'||result?.receipt?.state==='cancelled'){message.value='';error.value=result.receipt.error==='file_changed'?'ファイルが変更されました。未保存の入力を保持しています':`保存できませんでした: ${result.receipt.error ?? result.receipt.state}`;}else message.value='保存結果を確認してください';}catch(e){if(current())failure(e);}
}
function forgetSave(){
 if(editor.busy||editor.result?.phase!=='unknown'||!window.confirm('結果が不明な保存の追跡を終了し、ファイルを読み直します。未保存の入力は保持します。よろしいですか？'))return;
 const old=editor.document,result=editor.result;
 if(old?.dirty)realmTools.drafts[JSON.stringify([props.workspaceId,old.scope.project_dir,old.read.path])]={text:loadedPath.value===old.read.path&&loadedProject===old.scope.project_dir?text.value:old.draft,loaded:old.read.text,version:old.read.version};
 try{
  editor.forgetResult();editor.clearDocument();message.value='結果の追跡を終了しました。保存は再送されません';
  if(result && result.project===session.workspaces.get(props.workspaceId)?.projectDir){
   text.value=loaded.value='';loadedPath.value='';loadedProject=null;selection.value.path=result.path;void read(result.path);
  }
 }catch(e){failure(e);}
}

let projectSeen=session.workspaces.get(props.workspaceId)?.projectDir ?? null;
const cancelReads=new Set<()=>void>();
const stopObserve=native.observeWorkspace(document=>{
  const w=document?.snapshot.workspaces.find(w=>w.id===props.workspaceId),tab=w?.tabs.find(t=>t.id===props.tabId);
  const project=w?.project_dir??null;
  const bound=props.standalone===true ? !!w : (!!tab && !!props.ownerId && (tab.views.some(v=>v.id===props.ownerId&&v.extension_key==='builtin:workspace')||tab.panes.some(p=>p.content.kind==='app'&&p.content.binding.id===props.ownerId&&p.content.binding.extension_key==='builtin:workspace')));
  if(!bound||project!==projectSeen){projectSeen=project;generation++;for(const cancel of cancelReads)cancel();cancelReads.clear();editor.sync(null,generation);}
});
const rootEl = ref<HTMLElement | null>(null), visible=ref(false);
let visibility:IntersectionObserver|null=null;
function onPageVisibility(){if(document.hidden){visible.value=false;generation++;for(const cancel of cancelReads)cancel();cancelReads.clear();editor.sync(null,editorLease.generation());}else if(rootEl.value){visibility?.unobserve(rootEl.value);visibility?.observe(rootEl.value);}}
onMounted(()=>{
 if(!rootEl.value)return;document.addEventListener('visibilitychange',onPageVisibility);
 visibility=new IntersectionObserver(entries=>{
   const next=entries.some(e=>e.target===rootEl.value&&e.isIntersecting&&e.intersectionRect.width>0&&e.intersectionRect.height>0)&&!document.hidden;
   if(next===visible.value)return;visible.value=next;
   if(!next){generation++;for(const cancel of cancelReads)cancel();cancelReads.clear();editor.sync(null,editorLease.generation());}
   else if(props.kind==='file'){if(editor.document?.stale && !editor.locked)void restoreEditor();else if(selection.value.path && !editor.document && !editor.locked && text.value===loaded.value)void read(selection.value.path);}else if(props.kind!=='development')void refresh();
 });visibility.observe(rootEl.value);
});
const draftKey = (path: string) =>
  JSON.stringify([props.workspaceId, loadedProject, path]);
function rememberDraft() {
  if (!loadedPath.value || !loadedProject) return;
  const key = draftKey(loadedPath.value);
  if (text.value !== loaded.value)
    realmTools.drafts[key] = { text: text.value, loaded: loaded.value, version: version.value };
  else delete realmTools.drafts[key];
  const document=editor.document;
  if(!saveInFlight && !editor.locked && !editor.opening && document?.read.path===loadedPath.value && document.scope.workspace_id===props.workspaceId && document.scope.project_dir===loadedProject && document.read.version===version.value && document.read.text===loaded.value && document.draft!==text.value)editor.edit(text.value);
}
watch([text, loaded, version, loadedPath], rememberDraft);
function beforeUnload(e: BeforeUnloadEvent) {
  if (tools.hasDrafts()) {
    e.preventDefault();
    e.returnValue = "";
  }
}
window.addEventListener("beforeunload", beforeUnload);
onBeforeUnmount(() => {
  rememberDraft();
  mounted=false;generation++;document.removeEventListener('visibilitychange',onPageVisibility);visibility?.disconnect();visibility=null;
  for(const cancel of cancelReads)cancel();cancelReads.clear();stopObserve();editorLease.release();realmTools.release();
  window.removeEventListener("beforeunload", beforeUnload);
});
const dirty = computed(() => text.value !== loaded.value);
async function call(operation:WorkspaceToolsParams["operation"],extra:Partial<WorkspaceToolsParams>={}):Promise<WorkspaceToolsResult> {
  const epoch=generation,connection=client.connectionId,project=session.workspaces.get(props.workspaceId)?.projectDir;
  if(!project || !connection || client.phase!=='ready')throw new Error('PJフォルダを確認してください');
  let cancel!:()=>void;const cancelled=new Promise<void>(resolve=>{cancel=resolve;});cancelReads.add(cancel);
  const current=()=>{
    const w=client.state?.snapshot.workspaces.find(w=>w.id===props.workspaceId&&w.project_dir===project);
    const tab=w?.tabs.find(t=>t.id===props.tabId);
    const ownerOk=props.standalone===true ? !!w : (!!props.ownerId&&!!tab&&(tab.views.some(v=>v.id===props.ownerId&&v.extension_key===BUILTIN_WORKSPACE_KEY)||tab.panes.some(p=>p.content.kind==='app'&&p.content.binding.id===props.ownerId&&p.content.binding.extension_key===BUILTIN_WORKSPACE_KEY)));
    return visible.value&&!document.hidden&&epoch===generation&&client.connectionId===connection&&client.phase==='ready'&&native.workspaceLocal()&&session.workspaces.get(props.workspaceId)?.projectDir===project&&ownerOk;
  };
  try {
    if(!current())throw new Error('stale-workspace-view');
    if(operation==='git-log'){const r=await client.gitGraph(props.workspaceId,cancelled);if(!current())throw new Error('stale-workspace-view');if(r.status==='not_repository')throw new Error('Git リポジトリではありません');return {text:r.text,truncated:r.truncated};}
    if(operation==='git-status'){const r=await client.gitChanges(props.workspaceId,cancelled);if(!current())throw new Error('stale-workspace-view');if(r.status==='not_repository')throw new Error('Git リポジトリではありません');return {files:r.files};}
    if(operation==='git-diff'){
      const r=extra.commit?await client.gitCommitDiff(props.workspaceId,extra.commit,extra.path||null,cancelled):await client.gitWorktreeDiff(props.workspaceId,extra.staged?'staged':'unstaged',extra.path||null,cancelled);
      if(!current())throw new Error('stale-workspace-view');if(r.status==='not_repository')throw new Error('Git リポジトリではありません');if(r.status==='commit_not_found')throw new Error('コミットが見つかりません');if(r.status==='not_commit')throw new Error('指定はコミットではありません');if(r.status==='untracked')message.value=r.patch?'未追跡ファイルの本文':'未追跡ファイルの本文は空です';return {text:r.patch};
    }
    const scope=await client.fileScope(props.workspaceId,cancelled);if(!current()||scope.project_dir!==project)throw new Error('stale-workspace-view');
    if(operation==='list'){const r=await client.fileList(scope.scope_id,extra.path??'',cancelled);if(!current())throw new Error('stale-workspace-view');if(r.skipped)message.value=`${r.skipped} 件を表示できませんでした`;return {entries:r.entries.map(e=>({name:e.name,path:r.path?r.path+'/'+e.name:e.name,directory:e.kind==='directory',link:false})),truncated:r.limited};}
    if(operation==='search'){const r=await client.fileSearch(scope.scope_id,'',extra.query??'',extra.grep?'text':'name',extra.caseSensitive??false,cancelled);if(!current())throw new Error('stale-workspace-view');if(r.skipped)message.value=`${r.skipped} 件を検索できませんでした`;return {matches:r.matches.map(m=>({path:m.path,...(m.line===null?{}:{line:m.line}),...(m.snippet===null?{}:{text:m.snippet})})),truncated:r.limited};}
    if(operation==='read'){
      editor.sync(scope,editorLease.generation());const stamp=editor.beginRead(extra.path??'');
      try {const r=await client.fileRead(scope.scope_id,extra.path??'',cancelled);if(!current()||!editor.completeRead(stamp,r))throw new Error('stale-workspace-view');return {text:r.text,version:r.version};}
      catch(error){editor.cancelRead();throw error;}
    }
    throw new Error('利用できない操作です');
  } finally {cancelReads.delete(cancel);}
}

function failure(e: unknown) {
  if (e instanceof Error && e.message === "stale-workspace-view") return;
  error.value = e instanceof Error ? e.message : "操作に失敗しました";
}
const flattened = computed(() => {
  const out: { path: string; name: string; directory: boolean; link: boolean; depth: number }[] =
    [];
  function walk(es: typeof roots.value, depth: number) {
    for (const e of es) {
      out.push({ ...e, depth });
      if (expanded.value.has(e.path)) walk(children.value[e.path] ?? [], depth + 1);
    }
  }
  walk(roots.value, 0);
  return out;
});
async function refresh() {
  error.value = "";
  busy.value = true;
  try {
    if (props.kind === "files") {
      roots.value = (await call("list")).entries ?? [];
      children.value = {};
      expanded.value = new Set();
    }
    if (props.kind === "git-graph") history.value = (await call("git-log")).text ?? "";
    if (props.kind === "git-diff") {
      files.value = (await call("git-status")).files ?? [];
      await loadDiff();
    }
  } catch (e) {
    failure(e);
  } finally {
    busy.value = false;
  }
}
async function toggle(path: string) {
  try {
    if (expanded.value.has(path)) {
      expanded.value.delete(path);
      return;
    }
    children.value[path] = (await call("list", { path })).entries ?? [];
    expanded.value.add(path);
  } catch (e) {
    failure(e);
  }
}
async function addCompanion(viewId:'file'|'git-diff') {
  const tab=session.tabs.get(props.tabId), project=session.workspaces.get(props.workspaceId)?.projectDir, connection=client.connectionId, epoch=generation;
  if(!tab||!project||!connection)return;
  const current=()=>epoch===generation&&client.connectionId===connection&&session.workspaces.get(props.workspaceId)?.projectDir===project&&session.tabs.get(props.tabId)?.workspaceId===props.workspaceId;
  try {
    const catalog=await native.apps.requireCatalog(props.workspaceId,current);if(!current())return;
    native.apps.submit({kind:'add_builtin_view',tab_id:props.tabId,pane_id:tab.nativeApp?.paneId??tab.focusedPaneId,view_id:viewId,placement:'float'},()=>current()&&native.apps.catalog.catalog?.source_revision===catalog.source_revision);
  } catch(e) {failure(e);}
}

async function choose(path: string, line = 1) {
  selection.value.path = path;
  selection.value.line = line;
  if(props.kind==='files' && session.tabs.get(props.tabId)?.nativeApp?.extensionKey!==BUILTIN_WORKSPACE_KEY && !session.tabs.get(props.tabId)?.views?.some(v=>v.extensionKey===BUILTIN_WORKSPACE_KEY&&v.viewId==='file'&&v.target==='tab'))await addCompanion('file');
}
async function search() {
  searching.value = true;
  error.value = "";
  try {
    const r = await call("search", {
      query: query.value,
      grep: grep.value,
      caseSensitive: caseSensitive.value,
    });
    matches.value = r.matches ?? [];
    truncated.value = !!r.truncated;
    searched.value = true;
  } catch (e) {
    failure(e);
  } finally {
    searching.value = false;
  }
}
async function read(path: string, force = false) {
  if (!path) return;
  if (saveInFlight) {
    if (selection.value.path === path) selection.value.path = loadedPath.value;
    return;
  }
  if (
    dirty.value &&
    !force &&
    !window.confirm("未保存の変更を破棄して別のファイルを開きますか？")
  ) {
    selection.value.path = loadedPath.value;
    return;
  }
  const oldPath = loadedPath.value;
  const oldText = text.value;
  const discard = dirty.value;
  if (discard) force = true;
  const token = ++generation;
  const busyRequest = ++fileBusyRequest;
  busy.value = true;
  error.value = "";
  message.value = "";
  try {
    const r = await call("read", { path });
    if (token !== generation) return;
    // 読込中に新たに編集された入力は、先の確認では破棄されない。
    if (loadedPath.value !== oldPath || text.value !== oldText) {
      if (selection.value.path === path) selection.value.path = oldPath;
      message.value = "読み込み中に編集された入力を保持しました";
      return;
    }
    if (discard) delete realmTools.drafts[draftKey(oldPath)];
    text.value = loaded.value = r.text ?? "";
    version.value = r.version ?? "";
    loadedPath.value = path;
    loadedProject=session.workspaces.get(props.workspaceId)?.projectDir ?? null;
    pathInput.value = path;
    const draft = realmTools.drafts[draftKey(path)];
    if (draft && !force) {
      if(draft.version!==r.version || draft.loaded!==r.text){text.value=draft.text;loaded.value=draft.loaded;version.value=draft.version;editing.value=true;error.value='ファイルが変更されました。未保存の入力を保持しています';editor.sync(null,editorLease.generation());return;}
      text.value = draft.text;
      loaded.value = draft.loaded;
      version.value = draft.version;
      editing.value = true;
      message.value = "未保存の編集を復元しました";
    } else {
      editing.value = false;
      delete realmTools.drafts[draftKey(path)];
    }
    if(editor.document && text.value!==editor.document.draft)editor.edit(text.value);
    await nextTick();
    rootEl.value?.querySelector(".selected-line")?.scrollIntoView({ block: "nearest" });
  } catch (e) {
    if (token === generation) {
      if (selection.value.path === path) selection.value.path = oldPath;
      failure(e);
    }
  } finally {
    if (busyRequest === fileBusyRequest) busy.value = false;
  }
}
async function save() {
  if(!visible.value||document.hidden||!native.workspaceLocal()||busy.value||composing.value||!loadedPath.value||!dirty.value||!editor.document)return;
  const saving=text.value,current=captureOwner();if(!current())return;const busyRequest=++fileBusyRequest;saveInFlight=true;busy.value=true;error.value='';
  try {
    editor.edit(text.value);if(!editor.canSave)throw new Error('現在のファイルでは保存できません');
    const document=editor.document!;
    const key=JSON.stringify([props.workspaceId,document.scope.project_dir,document.read.path]);
    const captured={text:saving,loaded:loaded.value,version:version.value};
    realmTools.drafts[key]=captured;
    editorLease.trackDraft(realmTools.drafts,key,document.read.document_id,captured);
    await editor.save();
    if(!current())return;const result=editor.result;
    if(result?.phase==='known'&&result.receipt?.state==='saved'){
      const document=editor.document;loaded.value=saving;version.value=result.receipt.version??version.value;
      if(document?.external)error.value='保存後にファイルが変更されました。入力を保持しています';else message.value='保存しました';
    }else if(result?.receipt?.state==='failed'||result?.receipt?.state==='cancelled'){message.value='';error.value=result.receipt.error==='file_changed'?'ファイルが変更されました。未保存の入力を保持しています':`保存できませんでした: ${result.receipt.error ?? result.receipt.state}`;}else if(result?.phase==='rejected'||result?.phase==='not_sent')error.value=result.problem==='file_changed'?'ファイルが変更されました。未保存の入力を保持しています':`保存できませんでした: ${result.problem ?? '不明'}`;
    else message.value=result?.phase==='unknown'?'保存結果を確認できません。再送せず結果を確認してください。':'保存結果を確認してください。';
  }catch(e){if(current())failure(e);}finally{saveInFlight=false;if(busyRequest===fileBusyRequest)busy.value=false;}
}

function saveKey(event: KeyboardEvent) {
  if (!(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== "s") return;
  event.preventDefault();
  if (!event.isComposing && event.keyCode !== 229 && !composing.value) void save();
}
async function loadDiff() {
  const request = ++diffRequest;
  error.value = "";
  try {
    const result = await call("git-diff", {
      path: diffPath.value,
      staged: staged.value,
      ...(selection.value.commit ? { commit: selection.value.commit } : {}),
    });
    if (request === diffRequest) diff.value = result.text || "変更はありません";
  } catch (e) {
    if (request === diffRequest) failure(e);
  }
}
async function commit(line: string) {
  const hash = line.match(/^[ |*\/\\_.\-]*((?:[a-f0-9]{40}|[a-f0-9]{64}))(?:\s|$)/)?.[1];
  if(!hash)return;selection.value.commit=hash;
  if(session.tabs.get(props.tabId)?.nativeApp?.extensionKey!==BUILTIN_WORKSPACE_KEY && !session.tabs.get(props.tabId)?.views?.some(v=>v.extensionKey===BUILTIN_WORKSPACE_KEY&&v.viewId==='git-diff'&&v.target==='tab'))await addCompanion('git-diff');
}
watch(
  [() => props.workspaceId, () => props.kind, () => session.workspaces.get(props.workspaceId)?.projectDir],
  (values, previous) => {
    generation++;
    if(previous?.length && loadedPath.value && text.value!==loaded.value)realmTools.drafts[draftKey(loadedPath.value)]={text:text.value,loaded:loaded.value,version:version.value};
    roots.value = [];
    children.value = {};
    history.value = "";
    files.value = [];
    diff.value = "";
    if(previous?.length || !editor.document){text.value=loaded.value="";loadedPath.value="";loadedProject=null;}
    if (previous && (previous[0] !== values[0] || previous[2] !== values[2]))
      selection.value.path = "";
    searched.value = false;
    if (props.kind !== "development" && visible.value) void refresh();
  },
  { immediate: true },
);
watch(
  () => selection.value.path,
  (path) => {
    if (props.kind === "file" && visible.value && path !== loadedPath.value) void read(path);
  },
  { immediate: true },
);
watch(
  () => selection.value.path,
  () => {
    if (props.kind === "development") mobileSection.value = "file";
  },
);
watch(
  () => selection.value.line,
  async () => {
    if (props.kind === "file") {
      await nextTick();
      rootEl.value?.querySelector(".selected-line")?.scrollIntoView({ block: "nearest" });
    }
  },
);
watch(
  () => selection.value.commit,
  () => {
    if (props.kind === "development") mobileSection.value = "git-diff";
  },
);
watch([staged, diffPath, () => selection.value.commit], () => {
  if (props.kind === "git-diff") void loadDiff();
});
</script>
<template>
  <section ref="rootEl" class="workspace-view" :data-workspace-view="kind">
    <template v-if="kind === 'development'">
      <nav class="development-mobile-nav">
        <button
          v-for="section in ['files', 'file', 'git-graph', 'git-diff']"
          :key="section"
          :aria-pressed="mobileSection === section"
          @click="mobileSection = section"
        >
          {{
            { files: "ファイル", file: "表示・編集", "git-graph": "Gitグラフ", "git-diff": "差分" }[
              section
            ]
          }}
        </button>
      </nav>
      <div class="development-layout">
        <WorkspaceView
          v-for="section in ['files', 'file', 'git-graph', 'git-diff'] as const"
          :key="section"
          :class="[
            'development-' + section,
            {
              'mobile-hidden': mobileSection !== section,
              'desktop-hidden':
                section === 'git-graph'
                  ? mobileSection === 'git-diff'
                  : section === 'git-diff'
                    ? mobileSection !== 'git-diff'
                    : false,
            },
          ]"
          :workspace-id="workspaceId"
          :target-pane-id="targetPaneId"
          :tab-id="tabId"
          :owner-id="ownerId"
          :standalone="standalone"
          :kind="section"
          :show-heading="true"
        />
      </div>
    </template>
    <template v-else>
      <header v-if="kind !== 'files' || showHeading" class="workspace-toolbar">
        <strong v-if="showHeading">{{
          {
            files: "ファイルツリー",
            file: "ファイル表示・編集",
            "git-graph": "Gitグラフ",
            "git-diff": "Git差分",
          }[kind]
        }}</strong
        ><button data-assistant-action :disabled="busy" @click="kind === 'file' ? read(loadedPath) : refresh()">
          再読込</button
        ><span v-if="busy" role="status">読込中…</span>
      </header>
      <p v-if="error" class="workspace-error" role="alert">{{ error }}</p>
      <p v-if="message" role="status">{{ message }}</p>
      <p v-if="kind==='file' && editorStatus && (editorStatus.project!==session.workspaces.get(workspaceId)?.projectDir || editorStatus.phase!=='known' || editorStatus.receipt?.state!=='saved')" role="status">保存結果（{{ editorStatus.project }} / {{ editorStatus.path }}）: {{ editorStatus.receipt?.state ?? editorStatus.phase }} <button v-if="editorCanCheck" type="button" @click="checkSave">結果を確認</button><button v-if="editorStatus.phase==='unknown' && !editor.busy" type="button" @click="forgetSave">追跡を終了して読み直す</button></p>
      <template v-if="kind === 'files'">
        <form class="workspace-search" @submit.prevent="search">
          <input
            v-model="query"
            aria-label="ファイル検索語"
            placeholder="ファイル名・内容を検索"
            required
          /><button data-assistant-action :disabled="searching">検索</button
          ><label><input v-model="grep" type="checkbox" />内容をGrep</label
          ><label><input v-model="caseSensitive" type="checkbox" />大文字小文字を区別</label>
          <button data-assistant-action v-if="!showHeading" type="button" :disabled="busy" @click="refresh">
            再読込
          </button>
          <span v-if="busy && !showHeading" role="status">読込中…</span>
        </form>
        <template v-if="searched"
          ><button @click="searched = false">ツリーへ戻る</button>
          <p v-if="truncated" role="status">検索上限に達しました。検索語を絞ってください。</p>
          <p v-if="!matches.length">該当するファイルはありません</p>
          <div class="workspace-list">
            <button v-for="(m, i) in matches" :key="i" @click="choose(m.path, m.line)">
              {{ m.path }}{{ m.line ? ":" + m.line : "" }}<small v-if="m.text">{{ m.text }}</small>
            </button>
          </div></template
        >
        <div v-else class="workspace-list">
          <button
            v-for="e in flattened"
            :key="e.path"
            :style="{ paddingLeft: 8 + e.depth * 16 + 'px' }"
            @click="e.directory ? toggle(e.path) : choose(e.path)"
          >
            {{ e.directory ? (expanded.has(e.path) ? "▾ " : "▸ ") : "· " }}{{ e.name
            }}{{ e.link ? " ↗" : "" }}
          </button>
        </div>
      </template>
      <template v-if="kind === 'file'">
        <form class="workspace-search" @submit.prevent="read(pathInput)">
          <input
            v-model="pathInput"
            aria-label="ファイルの相対パス"
            placeholder="PJ内のファイルパス"
          /><button data-assistant-action>開く</button>
        </form>
        <div v-if="loadedPath" class="workspace-toolbar">
          <span class="workspace-path">{{ loadedPath }}{{ dirty ? " *" : "" }}</span
          ><label><input v-model="editing" type="checkbox" />編集</label
          ><button data-assistant-action :disabled="!dirty || busy || !editorWritable" @click="save">保存</button>
        </div>
        <textarea
          v-if="editing"
          v-model="text"
          class="workspace-editor"
          aria-label="ファイル編集"
          spellcheck="false"
          @keydown="saveKey"
          @compositionstart="composing = true"
          @compositionend="composing = false"
        />
        <div v-else class="workspace-code">
          <pre
            v-for="(line, i) in text.split('\n')"
            :key="i"
            :class="{ 'selected-line': selection.line === i + 1 }"
          ><span>{{i+1}}</span>{{line||' '}}</pre>
        </div>
      </template>
      <template v-if="kind === 'git-graph'"
        ><div class="workspace-code"><GitHistoryGraph :history="history" @select="commit" /></div
      ></template>
      <template v-if="kind === 'git-diff'">
        <div class="workspace-toolbar">
          <label><input v-model="staged" type="checkbox" />ステージ済み</label
          ><button
            @click="
              selection.commit = '';
              diffPath = '';
            "
          >
            作業中の差分
          </button>
        </div>
        <form class="workspace-search" @submit.prevent="loadDiff">
          <input
            v-model="selection.commit"
            aria-label="コミットSHA"
            placeholder="コミットSHA（省略で作業差分）"
            pattern="[a-f0-9]{40,64}"
          /><button data-assistant-action>表示</button>
        </form>
        <select v-model="diffPath" aria-label="差分のファイル">
          <option value="">すべてのファイル</option>
          <option v-for="f in files" :key="f.path" :value="f.path" :disabled="f.path.endsWith('/') || (f.status==='??' ? staged : (staged ? f.status[0]===' ' : f.status[1]===' '))">
            {{ f.status }} {{ f.path }}
          </option>
        </select>
        <div class="workspace-code">
          <pre
            v-for="(line, i) in diff.split('\n')"
            :key="i"
            :class="{
              'diff-added': line.startsWith('+'),
              'diff-deleted': line.startsWith('-'),
              'diff-hunk': line.startsWith('@@'),
            }"
            >{{ line }}</pre>
        </div>
      </template>
    </template>
  </section>
</template>
<style scoped>
.workspace-view {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
  color: var(--soda-fg);
  background: var(--soda-bg);
  font: 13px system-ui;
  box-sizing: border-box;
}
.workspace-toolbar {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  padding: 6px;
  border-bottom: 1px solid var(--soda-menu-border);
}
.workspace-toolbar strong {
  flex: 1;
}
.workspace-view button,
.workspace-view input,
.workspace-view select {
  font: inherit;
  color: inherit;
  background: var(--soda-menu-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 4px;
  padding: 5px;
  box-sizing: border-box;
  min-width: 0;
}
.workspace-view button {
  cursor: pointer;
}
.workspace-view input[type="checkbox"] {
  width: auto;
}
.workspace-search {
  display: flex;
  gap: 6px;
  flex-wrap: wrap;
  padding: 6px;
}
.workspace-search > input {
  flex: 1;
  min-width: 100px;
}
.workspace-list,
.workspace-code {
  flex: 1;
  overflow: auto;
  min-height: 0;
}
.workspace-list button {
  display: block;
  text-align: left;
  width: 100%;
  border: 0;
  border-radius: 0;
  padding: 6px 8px;
  background: none;
  overflow-wrap: anywhere;
}
.workspace-list button:hover {
  background: var(--soda-menu-hover-bg);
}
.workspace-list small {
  display: block;
  opacity: 0.8;
}
.workspace-code pre {
  margin: 0;
  padding: 1px 6px;
  font: 13px/1.6 monospace;
  white-space: pre;
  min-height: 1.6em;
}
.workspace-code pre span {
  display: inline-block;
  min-width: 4em;
  opacity: 0.75;
  user-select: none;
}
.workspace-path {
  flex: 1;
  overflow-wrap: anywhere;
}
.workspace-editor {
  flex: 1;
  min-height: 0;
  resize: none;
  padding: 8px;
  color: inherit;
  background: var(--soda-bg);
  border: 0;
  font: 13px/1.6 monospace;
  white-space: pre;
  tab-size: 2;
}
.workspace-error {
  color: var(--soda-error-fg);
  padding: 6px;
  overflow-wrap: anywhere;
}
.workspace-view p {
  margin: 4px 6px;
}
.selected-line {
  background: var(--soda-menu-hover-bg);
}
.diff-added {
  color: var(--soda-state-completed, #8fbc8f);
}
.diff-deleted {
  color: var(--soda-error-fg, #ff7777);
}
.diff-hunk {
  color: var(--soda-accent, #8bbcff);
}
.development-mobile-nav {
  display: flex;
  gap: 4px;
  padding: 4px;
}
.development-mobile-nav button:nth-child(-n + 2) {
  display: none;
}
.development-layout {
  display: grid;
  grid-template-columns: minmax(180px, 25%) minmax(0, 1fr);
  grid-template-rows: minmax(0, 65%) minmax(0, 35%);
  flex: 1;
  min-height: 0;
}
.development-files {
  grid-row: 1/3;
  border-right: 1px solid var(--soda-menu-border);
}
.development-file {
  grid-column: 2;
}
.development-git-graph {
  grid-column: 2;
  grid-row: 2;
}
.development-git-diff {
  grid-column: 2;
  grid-row: 2;
}
.desktop-hidden {
  display: none;
}
@media (max-width: 767px) {
  .development-mobile-nav button:nth-child(-n + 2) {
    display: block;
  }
  .development-mobile-nav {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 4px;
  }
  .development-layout {
    display: flex;
    flex-direction: column;
  }
  .development-layout > .workspace-view {
    flex: 1;
    display: flex;
  }
  .development-layout > .mobile-hidden {
    display: none;
  }
  .workspace-view button {
    min-height: 36px;
  }
  .workspace-code pre {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
}
</style>
