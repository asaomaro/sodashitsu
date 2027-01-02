<script setup lang="ts">
import { computed, inject, nextTick, ref, watch } from "vue";
import { BUILTIN_WORKSPACE_KEY, BUILTIN_WEB_VIEWS, viewSupportsTarget } from "@sodashitsu/protocol";
import type { Tab, TabViewInstance } from "@sodashitsu/protocol";
import { ConnectionKey,NativeCompositionKey } from "../injection.js";
import { useSessionStore } from "../store/session.js";
import { displayStateFor, useSeenStore } from "../store/seen.js";
import StateIcon from "./StateIcon.vue";
import AppOperationStatus from "../../../../../src/components/AppOperationStatus.vue";
import { useViewStore } from "../store/view.js";
import {
  appFocusedWorkerId,
  appLayoutMode,
  appOpenTerminalRequest,
  appTerminalBarOverrides,
  focusAppWorker,
  setAppLayoutMode,
  type AppLayoutMode,
} from "../store/pjPanel.js";

const props = defineProps<{ tab: Tab; showAddButton?: boolean }>();
const conn = inject(ConnectionKey);
const native=inject(NativeCompositionKey,null);
const session = useSessionStore(), seen = useSeenStore(), view = useViewStore();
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
const candidates=computed(()=>[...(catalog.value?.candidates.flatMap(c=>c.views.map(v=>({key:JSON.stringify([c.selection.extension_key,v.declaration.id]),ext:{key:c.selection.extension_key,id:c.extension_id,scope:c.scope,state:'running',selection:c.selection},def:{id:v.declaration.id,title:v.declaration.title,requiresProject:v.declaration.requires_project,placements:v.declaration.placements,targets:v.declaration.targets,assistant:v.declaration.assistant},available:v.available})))??[])]);
const chosen=ref<{selection:import('../../../../../src/apps').AppSelection;revision:number}|null>(null);
const builtinRevision=ref<number|null>(null);
const filtered = computed(() =>
  candidates.value
    .filter((c) => c.def.targets?.some(t=>t===target.value)===true)
    .filter((c) => `${c.def.title} ${c.ext.id}`.toLowerCase().includes(search.value.toLowerCase())),
);
const selected = computed(() => filtered.value.find((c) => c.key === choice.value));
const workers = computed(() =>
  [...session.panes.values()].filter((p) => p.tabId === props.tab.id && !p.virtual),
);
function paneInWorkspace(p: { tabId: string; virtual?: boolean } | undefined): boolean {
  if (!p || p.virtual) return false;
  return session.tabs.get(p.tabId)?.workspaceId === props.tab.workspaceId;
}

const barWorkers = computed(() => {
  const displayPaneId = props.tab.displayPaneId;
  const overrides = displayPaneId ? appTerminalBarOverrides.value[displayPaneId] : undefined;
  if (overrides && overrides.length > 0) {
    return overrides
      .map((item) => {
        const pane = session.panes.get(item.paneId);
        if (!pane || !paneInWorkspace(pane)) return null;
        return { pane, label: item.label, role: item.role };
      })
      .filter((x): x is { pane: (typeof workers.value)[number]; label: string; role: string | undefined } => x !== null);
  }
  const sameTab = [...session.panes.values()].filter(
    (p) => p.tabId === props.tab.id && !p.virtual,
  );
  const otherTabs = [...session.panes.values()].filter(
    (p) => paneInWorkspace(p) && p.tabId !== props.tab.id,
  );
  return [...sameTab, ...otherTabs].map((pane) => ({
    pane,
    label: workerLabel(pane),
    role: undefined as string | undefined,
  }));
});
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
async function selectLayout(mode: AppLayoutMode) {
  setAppLayoutMode(mode);
  const want: "app" | "terminal" = mode === "app" ? "app" : "terminal";
  if (props.tab.nativeApp && props.tab.nativeApp.perspective !== want) {
    await perspective(want);
  }
}

async function selectWorker(paneId: string | null) {
  focusAppWorker(paneId);
  if (appLayoutMode.value === "app") {
    setAppLayoutMode("split");
  }
  const targetPane = paneId ? session.panes.get(paneId) : null;
  const inSameTab = !!targetPane && targetPane.tabId === props.tab.id;
  if (props.tab.nativeApp && props.tab.nativeApp.perspective !== "terminal") {
    await perspective("terminal", inSameTab ? (paneId ?? undefined) : undefined);
  } else if (paneId && inSameTab) {
    view.focusPane(paneId);
    void conn?.request("pane.focus", { paneId }).catch(() => undefined);
  }
}

watch(
  () => appOpenTerminalRequest.value,
  async (req) => {
    if (!req || !props.tab.nativeApp || req.displayPaneId !== props.tab.displayPaneId) return;
    if (req.mode === "app") {
      await selectLayout("app");
      return;
    }
    const targetPane = req.paneId ? session.panes.get(req.paneId) : null;
    focusAppWorker(targetPane && paneInWorkspace(targetPane) ? targetPane.id : null);
    await selectLayout(req.mode);
    if (targetPane && targetPane.tabId === props.tab.id) {
      view.focusPane(targetPane.id);
      void conn?.request("pane.focus", { paneId: targetPane.id }).catch(() => undefined);
    }
  },
);

function workerState(p: (typeof workers.value)[number]) {
  if (!p.agent) return "idle" as const;
  return displayStateFor(p.agent, seen.getSeenSeq(p.agent.instanceId, p.agent.serverSeenSeq));
}

function workerLabel(p: (typeof workers.value)[number]): string {
  return p.agent?.name || p.agent?.label || p.label || p.title || "ターミナル";
}

</script>

<template>
  <div
    v-if="tab.nativeApp || showAddButton || operations.length"
    class="tab-views"
    data-app-shell-bar
    aria-label="アプリ共通バー"
  >
    <template v-if="tab.nativeApp">
      <strong class="app-bar-title">{{ tab.label }}</strong>
      <div class="tab-perspectives" role="group" aria-label="表示レイアウト">
        <button type="button" :aria-pressed="appLayoutMode === 'app'" @click="selectLayout('app')">
          アプリ
        </button>
        <button type="button" data-app-split-btn :aria-pressed="appLayoutMode === 'split'" @click="selectLayout('split')">
          並べて表示
        </button>
        <button type="button" :aria-pressed="appLayoutMode === 'terminal'" @click="selectLayout('terminal')">
          端末
        </button>
      </div>

      <div v-if="barWorkers.length" class="tab-workers" role="group" aria-label="アプリの作業端末">
        <button
          v-if="barWorkers.length > 1"
          type="button"
          class="worker-pill"
          :aria-pressed="appLayoutMode !== 'app' && appFocusedWorkerId === null"
          @click="selectWorker(null)"
        >
          すべて ({{ barWorkers.length }})
        </button>
        <button
          v-for="item in barWorkers"
          :key="item.pane.id"
          type="button"
          class="worker-pill"
          :data-app-worker="item.pane.id"
          :aria-pressed="appLayoutMode !== 'app' && (appFocusedWorkerId === item.pane.id || (barWorkers.length === 1 && appFocusedWorkerId === null))"
          :title="item.role ? `${item.label} (${item.role})` : item.label"
          @click="selectWorker(item.pane.id)"
        >
          <StateIcon :state="workerState(item.pane)" />
          <span>{{ item.label }}</span>
        </button>
      </div>
    </template>
    <details v-if="native && operations.length"><summary>アプリ操作の結果</summary>
      <AppOperationStatus v-for="op in operations" :key="op.id" :operation="op" :owner="native.apps.operations" :disabled="view.connectionState!=='open'" />
    </details>
    <button data-assistant-action v-if="showAddButton" class="tab-add-view" @click="open">ビューを追加</button>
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
              c.ext.scope === "user" ? "ユーザー" : "PJ"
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
        ><button data-assistant-action type="submit" :disabled="perspectiveBusy || !selected || !selected.available || missingProject || (!chosen || chosen.revision!==catalog?.source_revision)">追加</button>
      </div>
    </form>
  </dialog>
</template>

<style scoped>
.tab-views {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px 12px;
  padding: 6px 14px;
  flex: none;
  border-bottom: 1px solid var(--soda-menu-border, #44475a);
  background: color-mix(in srgb, var(--soda-menu-bg, #282a36) 60%, var(--soda-bg, #1e1f29));
  color: var(--soda-fg, #f8f8f2);
  font-size: 12px;
}
.app-bar-title {
  font-size: 13px;
  white-space: nowrap;
}
.tab-add-view {
  margin-left: auto;
  color: var(--soda-fg);
  background: var(--soda-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 7px;
  padding: 4px 10px;
  cursor: pointer;
}
.tab-add-view:hover {
  background: var(--soda-menu-hover-bg);
}
.tab-perspectives {
  display: inline-flex;
  gap: 2px;
  padding: 2px;
  border-radius: 8px;
  border: 1px solid var(--soda-menu-border, #44475a);
  background: var(--soda-bg, #1e1f29);
}
.tab-perspectives button {
  font: inherit;
  font-size: 11.5px;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 74%, transparent);
  background: transparent;
  border: 1px solid transparent;
  border-radius: 6px;
  padding: 3px 10px;
  cursor: pointer;
  white-space: nowrap;
}
.tab-perspectives button:hover {
  color: var(--soda-fg, #f8f8f2);
  background: color-mix(in srgb, var(--soda-fg, #f8f8f2) 6%, transparent);
}
.tab-perspectives button[aria-pressed="true"] {
  color: var(--soda-fg, #f8f8f2);
  background: color-mix(in srgb, var(--soda-accent, #62d8bd) 18%, var(--soda-menu-bg, #282a36));
  border-color: color-mix(in srgb, var(--soda-accent, #62d8bd) 48%, transparent);
  font-weight: 600;
}
.tab-workers {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 5px;
  min-width: 0;
}
.worker-pill {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font: inherit;
  font-size: 11.5px;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 80%, transparent);
  background: var(--soda-bg, #1e1f29);
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 999px;
  padding: 3px 10px;
  cursor: pointer;
  max-width: 200px;
}
.worker-pill span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.worker-pill:hover {
  border-color: color-mix(in srgb, var(--soda-accent, #62d8bd) 55%, var(--soda-menu-border));
  color: var(--soda-fg, #f8f8f2);
}
.worker-pill[aria-pressed="true"] {
  border-color: var(--soda-accent, #62d8bd);
  background: color-mix(in srgb, var(--soda-accent, #62d8bd) 16%, var(--soda-bg, #1e1f29));
  color: var(--soda-fg, #f8f8f2);
  font-weight: 600;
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
