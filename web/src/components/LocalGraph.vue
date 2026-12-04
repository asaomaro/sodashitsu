<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, shallowRef, watch } from 'vue';
import GraphLinksPanel, { type GraphLinkConnection } from './GraphLinksPanel.vue';
import GraphEdges from './GraphEdges.vue';
import GraphPaneCard from './GraphPaneCard.vue';
import GraphPlacementCanvas from './GraphPlacementCanvas.vue';
import GraphLimitNotices from './GraphLimitNotices.vue';
import GraphPaneDialog from './GraphPaneDialog.vue';
import type { GraphPaneAddResult, GraphPaneOperation } from '../graph-pane-operation';
import type { PaneAdd, PaneOptions } from '../graph-pane';
import type { Workspace } from '../protocol';
import type { GraphLimitNoticeRow } from '../graph-limit-notice';
import type { GraphMovement } from '../graph-placement';
import type { GraphArrangement, GraphLocation, GraphWorkspace } from '../agent-graph';
import type { GraphForkOrigin } from '../graph-fork-origins';
import type { GraphLinks } from '../graph-links';
import type { GraphRun, GraphRunUpdate } from '../graph-history';
import type { UUID } from '../protocol';

const props = defineProps<{
  workspaces: readonly GraphWorkspace[];
  arrangement?: GraphArrangement;
  loading: boolean;
  checking: boolean;
  moving: boolean;
  recovering: boolean;
  passiveLoading: boolean;
  error: string;
  revisionUnavailable: boolean;
  forkOrigins: readonly GraphForkOrigin[];
  forkOriginsUnavailable: boolean;
  linkConnection: () => GraphLinkConnection;
  limitNotices: readonly GraphLimitNoticeRow[];
  paneWorkspaces:readonly Workspace[];
  paneInitialWorkspace:UUID|null;
  paneInitialTab:UUID|null;
  paneOperation:GraphPaneOperation|null;
  paneOptions:(workspace:UUID,tab:UUID,current:()=>boolean)=>Promise<PaneOptions>;
  paneAdd:(request:PaneAdd,current:()=>boolean)=>Promise<GraphPaneAddResult>;
  paneRefresh:(current:()=>boolean)=>Promise<void>;
  paneContinue:(current:()=>boolean)=>Promise<void>;
}>();
const emit = defineEmits<{
  refresh: [];
  close: [];
  select: [location: GraphLocation];
  move: [intent: GraphMovement];
  draft: [active: boolean];
  settingsRevision: [revision: number];
}>();
const dialog = ref<HTMLDialogElement>(), refresh = ref<HTMLButtonElement>();
const surface = ref<HTMLDivElement>(), canvas = ref<InstanceType<typeof GraphPlacementCanvas>>();
const linksButton = ref<HTMLButtonElement>(), linksPanel = ref<InstanceType<typeof GraphLinksPanel>>();
const paneButton=ref<HTMLButtonElement>(), paneOpen=ref(false);
const links = shallowRef<GraphLinkConnection>();
const edgeSettings = shallowRef<GraphLinks>();
const edgeError = ref(false);
const watchError = ref(false);
const highlights = reactive(new Map<UUID, GraphRun['result']>());
const highlightTimers = new Map<UUID, ReturnType<typeof setTimeout>>();
const historyScope = reactive({
  generation: 0, blocked: false, recovered: 0, changes: new Map<UUID, number>(),
  includes: (id: UUID) => edgeSettings.value?.links.some(link => link.id === id) === true,
});
const connection = props.linkConnection();
let stopWatching: (() => void) | undefined;
let live = true;
let settingsGeneration = 0;
let settingsReads = 0;
let limitRefreshPending = false;
let passiveRefreshActive = false;
let passiveRefreshObsolete = false;
let placementSettingsRevision = -1;
let latestRevision = -1;
let runRevision = 0;
let needsHistoryRecovery = false;
const wide = ref(false);
let viewport: MediaQueryList | undefined;
const placement = computed(() => wide.value && props.arrangement?.positions.size ? props.arrangement : undefined);
const listed = computed(() => {
  const arrangement = placement.value;
  if (!arrangement) return props.workspaces;
  return props.workspaces.flatMap(workspace => {
    const tabs = workspace.tabs.flatMap(tab => {
      const panes = tab.panes.filter(pane => arrangement.unplaced.has(pane.pane_id));
      return panes.length ? [{ ...tab, panes }] : [];
    });
    return tabs.length ? [{ ...workspace, tabs }] : [];
  });
});
const selectionBlocked = computed(() => (props.loading && !props.passiveLoading)
  || props.checking || props.moving || !!links.value || paneOpen.value);
const blocked = computed(() => props.passiveLoading || selectionBlocked.value);

function preservePaneFocus(): void {
  const current = document.activeElement as HTMLElement | null;
  const focused = current?.dataset.graphPane;
  if (focused && dialog.value?.contains(current)) {
    void nextTick(() => {
      if (current?.isConnected) return;
      const node = dialog.value?.querySelector<HTMLButtonElement>(`button[data-graph-pane="${focused}"]`);
      if (node && !node.disabled) node.focus({ preventScroll: true });
      else focusRefresh();
    });
  }
}

function viewportChanged(event: MediaQueryListEvent): void {
  wide.value = !event.matches;
  preservePaneFocus();
}
watch(() => props.arrangement, preservePaneFocus);

function focusRefresh(): void {
  refresh.value?.focus();
}

function openLinks(): void {
  if (!links.value) links.value = connection;
}

function closeLinks(): void {
  links.value = undefined;
  void nextTick(() => {
    const button = linksButton.value;
    if (button?.isConnected && !button.disabled) button.focus();
    else focusRefresh();
  });
}

function requestClose(): void {
  if (paneOpen.value) { closePane(); return; }
  if (canvas.value?.cancelDraft()) return;
  if (linksPanel.value) linksPanel.value.requestClose();
  else if (links.value) closeLinks();
  else emit('close');
}
function openPane():void {
  if (canvas.value?.cancelDraft()) return;
  if (links.value) return;
  paneOpen.value=true;
}
function closePane():void {
  paneOpen.value=false;
  void nextTick(()=>{if(!live)return;const button=paneButton.value;if(button?.isConnected&&!button.disabled)button.focus();else focusRefresh();});
}

function adoptSettings(document: GraphLinks): boolean {
  if (!live || document.revision < latestRevision) return false;
  settingsGeneration++;
  latestRevision = document.revision;
  emit('settingsRevision', document.revision);
  edgeSettings.value = document;
  edgeError.value = false;
  const current = new Set(document.links.map(link => link.id));
  for (const link of highlights.keys()) if (!current.has(link)) clearHighlight(link);
  for (const link of historyScope.changes.keys()) if (!current.has(link)) historyScope.changes.delete(link);
  return true;
}

function invalidateSettings(): void {
  if (!live) return;
  settingsGeneration++;
  edgeSettings.value = undefined;
  edgeError.value = true;
  clearHighlights();
  historyScope.changes.clear();
}

async function fetchSettings(): Promise<void> {
  const mine = ++settingsGeneration;
  settingsReads++;
  const current = () => live && settingsGeneration === mine;
  try {
    const document = await connection.request(current);
    if (current()) adoptSettings(document);
  } catch {
    if (current()) invalidateSettings();
  } finally {
    settingsReads--;
    void refreshSettingsWhenIdle();
  }
}

function panelSettingsStarted(): void {
  if (passiveRefreshActive) passiveRefreshObsolete = true;
}

async function refreshSettingsWhenIdle(): Promise<void> {
  const revision = placementSettingsRevision;
  if (!live || passiveRefreshActive || settingsReads || linksPanel.value?.settingsBusy
      || !limitRefreshPending && revision <= latestRevision) return;
  const limitChanged = limitRefreshPending;
  limitRefreshPending = false;
  placementSettingsRevision = -1;
  passiveRefreshActive = true;
  passiveRefreshObsolete = false;
  const mine = settingsGeneration;
  const panel = linksPanel.value;
  let adopted = false;
  const current = () => live && !passiveRefreshObsolete && settingsGeneration === mine;
  try {
    const document = await connection.request(current);
    if (current()) {
      if (document.revision < revision) edgeError.value = true;
      else {
        adopted = adoptSettings(document);
        if (adopted && panel === linksPanel.value) panel?.adoptPassiveSettings(document);
      }
    }
  } catch {
    if (current()) edgeError.value = true;
  } finally {
    if (live && (passiveRefreshObsolete || settingsGeneration !== mine) && !adopted) {
      limitRefreshPending ||= limitChanged;
      placementSettingsRevision = Math.max(placementSettingsRevision, revision);
    }
    passiveRefreshActive = false;
    void refreshSettingsWhenIdle();
  }
}

watch(() => props.limitNotices.at(-1)?.id, (id, previous) => {
  if (id === undefined || id <= (previous ?? 0)) return;
  limitRefreshPending = true;
  void refreshSettingsWhenIdle();
}, { flush: 'post' });
watch(() => props.arrangement?.revision, revision => {
  if (revision === undefined || revision <= latestRevision) return;
  placementSettingsRevision = Math.max(placementSettingsRevision, revision);
  void refreshSettingsWhenIdle();
}, { flush: 'post' });
watch(() => linksPanel.value?.settingsBusy, () => { void refreshSettingsWhenIdle(); });

function clearHighlight(link: UUID): void {
  clearTimeout(highlightTimers.get(link));
  highlightTimers.delete(link);
  highlights.delete(link);
}

function clearHighlights(): void {
  for (const link of highlightTimers.keys()) clearHighlight(link);
}

function applyRunUpdate(update: GraphRunUpdate): void {
  if (update.kind === 'gap') {
    clearHighlights();
    historyScope.generation++;
    historyScope.blocked = true;
    historyScope.changes.clear();
    needsHistoryRecovery = true;
  } else if (update.kind === 'ready') {
    watchError.value = false;
    if (needsHistoryRecovery) {
      needsHistoryRecovery = false;
      const generation = historyScope.generation;
      void fetchSettings().then(() => {
        if (live && historyScope.generation === generation) {
          historyScope.blocked = false;
          historyScope.recovered++;
        }
      });
    }
  } else if (update.kind === 'unavailable') {
    watchError.value = true;
    historyScope.blocked = false;
  } else if (update.kind === 'fired' &&
      (!edgeSettings.value || edgeSettings.value.links.some(link => link.id === update.link))) {
    historyScope.changes.set(update.link, ++runRevision);
    clearHighlight(update.link);
    highlights.set(update.link, update.run.result);
    const timer = setTimeout(() => {
      if (highlightTimers.get(update.link) === timer) clearHighlight(update.link);
    }, 1500);
    highlightTimers.set(update.link, timer);
  }
}

function beginWatching(): void {
  stopWatching?.();
  watchError.value = false;
  stopWatching = connection.watch(() => live, applyRunUpdate);
}

function reload(): void {
  emit('refresh');
  if (watchError.value) beginWatching();
  const panel = linksPanel.value;
  if (panel) void panel.reload();
  else void fetchSettings();
}

defineExpose({ focusRefresh });
onMounted(() => {
  viewport = window.matchMedia('(max-width: 680px)');
  wide.value = !viewport.matches;
  viewport.addEventListener('change', viewportChanged);
  dialog.value?.showModal();
  focusRefresh();
  void fetchSettings();
  beginWatching();
});
onBeforeUnmount(() => {
  live = false;
  viewport?.removeEventListener('change', viewportChanged);
  stopWatching?.();
  clearHighlights();
});
</script>

<template>
  <dialog ref="dialog" class="local-graph" aria-labelledby="local-graph-title" @cancel.prevent="requestClose">
    <header class="graph-heading">
      <h2 id="local-graph-title">連携グラフ</h2>
      <div>
        <button ref="paneButton" type="button" :disabled="blocked || !!links" @click="openPane">{{paneOperation ? '追加の結果' : 'ペインを追加'}}</button>
        <button ref="linksButton" type="button" :aria-expanded="!!links" :disabled="(loading && !passiveLoading) || checking || moving"
          @click="links ? requestClose() : openLinks()">線の管理</button>
        <button ref="refresh" type="button" :disabled="moving" @click="reload">更新</button>
        <button type="button" class="quiet" @click="requestClose">閉じる</button>
      </div>
    </header>
    <GraphLimitNotices :rows="limitNotices" />
    <GraphPaneDialog v-if="paneOpen" :workspaces="paneWorkspaces" :graph="workspaces" :initial-workspace="paneInitialWorkspace" :initial-tab="paneInitialTab"
      :operation="paneOperation" :options="paneOptions" :add="paneAdd" :refresh="paneRefresh" :continue="paneContinue"
      @close="closePane" @select="location => emit('select',location)" />
    <p v-if="error" role="alert">{{ error }}</p>
    <p v-if="(loading && !passiveLoading) || checking" role="status">{{ checking ? '移動先を確認中' : '読み込み中' }}</p>
    <p v-else-if="moving" role="status">{{ recovering ? '確定した配置を確認中' : '配置を保存中' }}</p>
    <p v-else-if="!error && !workspaces.length" role="status">ペインがありません。</p>
    <p v-if="edgeError" role="status">連携線の現在の設定を読み込めませんでした。</p>
    <p v-if="watchError" role="status">配送結果を受信できません。更新してください。</p>
    <p v-if="revisionUnavailable" role="status">別の画面の変更を受信できません。更新してください。</p>
    <p v-if="forkOriginsUnavailable" role="status">分岐元を読み込めませんでした。更新してください。</p>

    <GraphLinksPanel v-if="links" ref="linksPanel" :connection="links" @close="closeLinks"
      :history-scope="historyScope" @settings="adoptSettings" @settings-started="panelSettingsStarted"
      @invalidated="invalidateSettings" />

    <div ref="surface" class="graph-canvas">
      <GraphPlacementCanvas v-if="placement" ref="canvas" :arrangement="placement" :disabled="blocked"
        :moving="moving" :recovering="recovering" :passive-loading="passiveLoading"
        @select="location => emit('select', location)" @move="intent => emit('move', intent)"
        @draft="active => emit('draft', active)" />
      <section v-for="workspace in listed" :key="workspace.workspace_id" class="graph-workspace">
        <h3>{{ workspace.label || workspace.workspace_id.slice(0, 8) }}</h3>
        <section v-for="tab in workspace.tabs" :key="tab.tab_id" class="graph-tab">
          <h4>{{ tab.label || tab.tab_id.slice(0, 8) }}</h4>
          <ul class="graph-panes">
            <li v-for="row in tab.panes" :key="row.pane_id">
              <GraphPaneCard :pane="row" :disabled="selectionBlocked && !moving"
                :aria-disabled="moving || undefined"
                @click="!selectionBlocked && emit('select', { workspace_id: workspace.workspace_id, tab_id: tab.tab_id, pane_id: row.pane_id })" />
            </li>
          </ul>
        </section>
      </section>
      <GraphEdges :surface="surface" :viewport="canvas?.viewport" :layout="canvas?.layout" :workspaces="workspaces"
        :settings="edgeSettings" :highlights="highlights" :fork-origins="forkOrigins" />
    </div>
  </dialog>
</template>

<style scoped>
.local-graph {
  width: min(54rem, calc(100vw - 2rem));
  max-height: min(80vh, 48rem);
  overflow: auto;
}
.graph-heading, .graph-heading div { display: flex; gap: .5rem; align-items: center; }
.graph-heading { justify-content: space-between; flex-wrap: wrap; }
.graph-canvas { position: relative; }
.graph-canvas > :deep(.graph-placement) + .graph-workspace { margin-top: .75rem; }
.graph-workspace { position: relative; padding: .75rem; border: 1px solid currentColor; border-radius: .5rem; }
.graph-workspace + .graph-workspace { margin-top: .75rem; }
.graph-workspace h3, .graph-tab h4 { margin: 0 0 .5rem; overflow-wrap: anywhere; }
.graph-tab + .graph-tab { margin-top: 1rem; }
.graph-panes {
  display: grid;
  gap: .5rem;
  grid-template-columns: repeat(auto-fit, minmax(min(11rem, 100%), 1fr));
  list-style: none;
  margin: 0;
  padding: 0;
}
</style>
