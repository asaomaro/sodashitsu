<script setup lang="ts">
import { computed, inject, nextTick, ref, watch } from "vue";
import { BUILTIN_WORKSPACE_KEY, BUILTIN_WEB_VIEWS, viewSupportsTarget } from "@sodashitsu/protocol";
import type { Tab, TabViewInstance } from "@sodashitsu/protocol";
import { ConnectionKey,NativeCompositionKey } from "../injection.js";
import { useSessionStore } from "../store/session.js";
import AppOperationStatus from "../../../../../src/components/AppOperationStatus.vue";
import { useViewStore } from "../store/view.js";

const props = defineProps<{ tab: Tab; showAddButton?: boolean }>();
const conn = inject(ConnectionKey);
const native=inject(NativeCompositionKey,null);
const session = useSessionStore(), view = useViewStore();
const dialog = ref<HTMLDialogElement | null>(null);
const choice = ref(""),
  target = ref<"tab" | "pane">("tab"),
  placement = ref<TabViewInstance["placement"]>("right"),
  paneId = ref("");
const search = ref("");
const workspace = computed(() => session.workspaces.get(props.tab.workspaceId));
const operations=computed(()=>{void native?.apps.revision.value;return (native?.apps.operations.views ?? []).filter(op=>!op.sending&&!op.reading&&(op.uncertain||op.error!==null||op.record?.status==='rejected'));});
const catalog=computed(()=>{void native?.apps.revision.value;const c=native?.apps.catalog.catalog;return c?.workspace_id===props.tab.workspaceId?c:null;});
const perspectiveBusy=computed(()=>{void native?.apps.revision.value;return !native || !catalog.value || native.apps.perspectiveChanging;});
const candidates=computed(()=>[...BUILTIN_WEB_VIEWS.map(def=>({key:JSON.stringify([BUILTIN_WORKSPACE_KEY,def.id]),ext:{key:BUILTIN_WORKSPACE_KEY,id:'標準',scope:'builtin' as const,state:'available',selection:null},def:{...def,requiresProject:true,placements:[...def.placements] as TabViewInstance['placement'][]},available:!!workspace.value?.projectDir && !!catalog.value})),...(catalog.value?.candidates.flatMap(c=>c.views.map(v=>({key:JSON.stringify([c.selection.extension_key,v.declaration.id]),ext:{key:c.selection.extension_key,id:c.extension_id,scope:c.scope,state:'running',selection:c.selection},def:{id:v.declaration.id,title:v.declaration.title,requiresProject:v.declaration.requires_project,placements:v.declaration.placements,targets:v.declaration.targets,assistant:v.declaration.assistant},available:v.available})))??[])]);
const chosen=ref<{selection:import('../../../../../src/apps').AppSelection;revision:number}|null>(null);
const builtinRevision=ref<number|null>(null);
const filtered = computed(() =>
  candidates.value
    .filter((c) => c.ext.scope==='builtin' ? viewSupportsTarget(c.def,target.value) : c.def.targets?.some(t=>t===target.value)===true)
    .filter((c) => `${c.def.title} ${c.ext.id}`.toLowerCase().includes(search.value.toLowerCase())),
);
const selected = computed(() => filtered.value.find((c) => c.key === choice.value));
const workers = computed(() =>
  [...session.panes.values()].filter((p) => p.tabId === props.tab.id && !p.virtual),
);
const missingProject = computed(
  () => selected.value?.def.requiresProject !== false && !workspace.value?.projectDir,
);
const places: Record<TabViewInstance["placement"], string> = {
  right: "右パネル",
  left: "左パネル",
  top: "上パネル",
  bottom: "下パネル",
  float: "浮いた窓",
  "band-top": "上の帯",
  "band-bottom": "下の帯",
};

async function perspective(value: "terminal" | "app",worker?:string) {
  if(!native || !props.tab.nativeApp || perspectiveBusy.value)return;
  const tab=props.tab.id,workspace=props.tab.workspaceId,initial=props.tab.nativeApp.perspective;
  const oldPane=view.focusedPaneId;
  const sameView=()=>view.tabId===tab && view.workspaceId===workspace && view.focusedPaneId===oldPane && !view.modalOpen;
  const current=()=>sameView() && session.tabs.get(tab)?.nativeApp?.perspective===initial;
  try {native.apps.submit({kind:'set_perspective',tab_id:tab,perspective:value},current,(document,outcome)=>{
    const target=document.snapshot.workspaces.find(w=>w.id===workspace)?.tabs.find(t=>t.id===tab);
    if(!('updated' in outcome)||target?.app_perspective!==value||!worker || !target.panes.some(p=>p.id===worker&&p.content.kind==='terminal') || !sameView())return;
    view.focusPane(worker);void conn?.request('pane.focus',{paneId:worker}).catch(()=>undefined);
  },sameView);}
  catch {view.toast('画面を切り替えられませんでした');}
}
async function open() {
  view.openDialogWithContext({ kind: "addView", tabId: props.tab.id });
}
function close() {
  dialog.value?.close();
  if (view.dialogContext?.kind === "addView") view.closeDialog();
}
watch(
  () => view.dialogContext,
  async (ctx) => {
    if (ctx?.kind !== "addView" || ctx.tabId !== props.tab.id) {
      dialog.value?.close();
      return;
    }
    search.value = "";
    choice.value = "";
    target.value = ctx.paneId ? "pane" : "tab";
    paneId.value = ctx.paneId ?? props.tab.focusedPaneId;
    await nextTick();
    dialog.value?.showModal();
  },
);
watch(search, () => {
  if (!filtered.value.some((c) => c.key === choice.value)) choice.value = "";
});
function select() {
  placement.value = selected.value?.def.placements[0] ?? "right";
  builtinRevision.value=selected.value?.ext.scope==='builtin' ? catalog.value?.source_revision ?? null : null;
  const c=selected.value,revision=catalog.value?.source_revision;chosen.value=c?.available && c.ext.selection && revision ? {selection:{...c.ext.selection},revision}:null;
}
async function add() {
  const item = selected.value;
  if (
    !item || perspectiveBusy.value || !item.available ||
    missingProject.value ||
    (target.value === "pane" && !workers.value.some((p) => p.id === paneId.value))
  )
    return;
  if(item.ext.scope==='builtin') {
    if(!native || !catalog.value || builtinRevision.value!==catalog.value.source_revision || target.value!=='tab' || !workspace.value?.projectDir)return;
    const tab=props.tab.id,workspaceId=props.tab.workspaceId,project=workspace.value.projectDir,revision=catalog.value.source_revision,ctx=view.dialogContext;
    const anchor=props.tab.nativeApp?.paneId ?? props.tab.focusedPaneId;
    const current=()=>view.tabId===tab&&view.workspaceId===workspaceId&&session.workspaces.get(workspaceId)?.projectDir===project&&catalog.value?.source_revision===revision;
    try {native.apps.submit({kind:'add_builtin_view',tab_id:tab,pane_id:anchor,view_id:item.def.id,placement:placement.value},current);if(view.dialogContext===ctx)close();}
    catch {view.toast('ビューを追加できません。PJフォルダを確認してください');}return;
  }
  const saved=chosen.value,source=catalog.value;
  if(!native||!saved||!source||saved.revision!==source.source_revision||JSON.stringify(saved.selection)!==JSON.stringify(item.ext.selection))return;
  const ctx=view.dialogContext,tab=props.tab.id,workspaceId=props.tab.workspaceId;
  const anchor=target.value==='pane'?paneId.value:(props.tab.nativeApp?.paneId ?? props.tab.focusedPaneId);
  const current=()=>view.tabId===tab && view.workspaceId===workspaceId && catalog.value?.source_revision===saved.revision;
  try {
    native.apps.submit({kind:'add_view',tab_id:tab,pane_id:anchor,selection:saved.selection,view_id:item.def.id,target:target.value,placement:placement.value},current);
    if(view.dialogContext===ctx)close();
  } catch {view.toast('ビューを追加できません。拡張の状態とPJフォルダを確認してください');}
}
async function showWorker(id: string) {
  if(workers.value.some(p=>p.id===id))await perspective('terminal',id);
}

</script>

<template>
  <div
    v-if="tab.nativeApp || showAddButton || operations.length"
    class="tab-views"
    aria-label="タブのビュー"
  >
    <div v-if="tab.nativeApp" class="tab-perspectives" role="group" aria-label="パースペクティブ">
      <button :disabled="perspectiveBusy" :aria-pressed="tab.nativeApp?.perspective === 'terminal'" @click="perspective('terminal')">
        作業画面
      </button>
      <button :disabled="perspectiveBusy" :aria-pressed="tab.nativeApp?.perspective === 'app'" @click="perspective('app')">
        アプリ画面
      </button>
    </div>
    <details v-if="native && operations.length"><summary>アプリ操作の結果</summary>
      <AppOperationStatus v-for="op in operations" :key="op.id" :operation="op" :owner="native.apps.operations" :disabled="view.connectionState!=='open'" />
    </details>
    <button data-assistant-action v-if="showAddButton" class="tab-add-view" @click="open">ビューを追加</button>
    <div v-if="tab.nativeApp && workers.length > 1" class="tab-workers" aria-label="ペインを選択">
      <span>ペインを選択:</span>
      <button v-for="p in workers" :key="p.id" @click="showWorker(p.id)">
        {{ p.agent?.label ?? p.label ?? "ターミナル"
        }}<span v-if="p.agent"> · {{ p.agent.state }}</span>
      </button>
    </div>
  </div>
  <dialog ref="dialog" class="view-picker" @click.self="close" @cancel.prevent="close">
    <form @submit.prevent="add">
      <h2>ビューを追加</h2>
      <label
        >検索<input v-model="search" type="search" placeholder="ビュー名・プラグイン名"
      /></label>
      <label
        >ビュー<select aria-label="ビュー" v-model="choice" @change="select">
          <option value="" disabled>ビューを選択</option>
          <option v-for="c in filtered" :key="c.key" :value="c.key" :disabled="!c.available">
            {{ c.def.title }} · {{ c.ext.id }}（{{
              c.ext.scope === "builtin" ? "標準" : c.ext.scope === "user" ? "ユーザー" : "PJ"
            }}）{{ c.available ? "" : "（未接続）" }}
          </option>
        </select></label
      >
      <p v-if="!candidates.some((c) => viewSupportsTarget(c.def, target))" role="status">
        この情報の対象に対応するビューがありません。対応するプラグインを導入・有効化してください。
      </p>
      <p v-else-if="!filtered.length" role="status">検索条件に一致するビューがありません。</p>
      <p>情報の対象: {{ target === "tab" ? "タブ全体" : "このペイン" }}</p>
      <label
        >配置<select aria-label="配置" v-model="placement">
          <option v-for="p in selected?.def.placements ?? []" :key="p" :value="p">
            {{ places[p] }}
          </option>
        </select></label
      >
      <p v-if="selected && missingProject" role="status">
        このビューにはワークスペースのPJフォルダ設定が必要です。
      </p>
      <div class="view-picker-actions">
        <button data-assistant-action type="button" @click="close">キャンセル</button
        ><button data-assistant-action type="submit" :disabled="perspectiveBusy || !selected || !selected.available || missingProject || (selected.ext.scope === 'builtin' ? builtinRevision!==catalog?.source_revision : (!chosen || chosen.revision!==catalog?.source_revision))">追加</button>
      </div>
    </form>
  </dialog>
</template>

<style scoped>
.tab-views {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  padding: 4px 8px;
  flex: none;
  border-bottom: 1px solid var(--soda-menu-border);
  font-size: 12px;
}
.tab-add-view {
  margin-left: auto;
  color: var(--soda-fg);
  background: var(--soda-menu-bg);
  border: var(--soda-shape-seg-border, 1px) solid var(--soda-menu-border);
  border-radius: var(--soda-shape-seg-radius, 4px);
  padding: var(--soda-shape-seg-pad-y, 4px) var(--soda-shape-seg-pad-x, 8px);
}
.tab-add-view:hover {
  background: var(--soda-menu-hover-bg);
}
.tab-perspectives,
.tab-workers {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}
.tab-views button {
  font: inherit;
  min-height: 26px;
}
.tab-perspectives button[aria-pressed="true"] {
  outline: 2px solid var(--soda-accent);
  outline-offset: -2px;
}
.tab-view-instance {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}
.view-picker {
  box-sizing: border-box;
  width: 420px;
  max-width: calc(100% - 16px);
  color: var(--soda-menu-fg);
  background: var(--soda-menu-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: var(--soda-shape-radius);
  padding: var(--soda-shape-pad, 16px);
}
.view-picker::backdrop {
  background: var(--soda-backdrop, rgba(0, 0, 0, 0.4));
}
.view-picker form {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.view-picker h2,
.view-picker p {
  margin: 0;
}
.view-picker h2 {
  font-size: 1.1em;
}
.view-picker label {
  display: flex;
  flex-direction: column;
  gap: 5px;
}
.view-picker input,
.view-picker select,
.view-picker button {
  font: inherit;
  box-sizing: border-box;
  min-height: 32px;
}
.view-picker input,
.view-picker select {
  width: 100%;
  padding: 5px 8px;
}
.view-picker-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
</style>
