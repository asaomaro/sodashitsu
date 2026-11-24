<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue';
import type { GraphArrangement, GraphLocation } from '../agent-graph';
import type { GraphRun } from '../graph-history';
import type { GraphLinks } from '../graph-links';
import type { UUID } from '../protocol';
import { fitGraphView, graphToScreen, GRAPH_NODE_HEIGHT, GRAPH_NODE_WIDTH, zoomGraphAt, type GraphViewport } from '../graph-viewport';
import GraphPaneCard from './GraphPaneCard.vue';
import GraphEdges from './GraphEdges.vue';

const props = defineProps<{
  arrangement: GraphArrangement;
  disabled: boolean;
  settings?: GraphLinks;
  highlights: ReadonlyMap<UUID, GraphRun['result']>;
}>();
const emit = defineEmits<{ select: [location: GraphLocation] }>();
const surface = ref<HTMLDivElement>();
const view = shallowRef<GraphViewport>({ zoom: 1, panX: 0, panY: 0 });
const cards = computed(() => props.arrangement.workspaces.flatMap(workspace => workspace.tabs.flatMap(tab => tab.panes.flatMap(pane => {
  const location = { workspace_id: workspace.workspace_id, tab_id: tab.tab_id, pane_id: pane.pane_id };
  const point = props.arrangement.positions.get(pane.pane_id);
  return point ? [{ pane, location, point }] : [];
}))));
const frames = computed(() => props.arrangement.workspaces.flatMap(workspace => {
  const frame = props.arrangement.frames.get(workspace.workspace_id);
  return frame ? [{ workspace, frame }] : [];
}));
const worldStyle = computed(() => {
  const { panX, panY, zoom } = view.value;
  return { transform: `translate(${panX}px, ${panY}px) scale(${zoom})` };
});
const layout = computed(() => ({ view: view.value, arrangement: props.arrangement }));

function fit(): void {
  const element = surface.value;
  if (!element) return;
  view.value = fitGraphView(frames.value.map(({ frame }) => ({
    x: frame.x, y: frame.y, w: frame.width, h: frame.height,
  })), { w: element.clientWidth, h: element.clientHeight });
}

function zoomBy(factor: number): void {
  const element = surface.value;
  if (props.disabled || !element) return;
  view.value = zoomGraphAt(view.value, view.value.zoom * factor,
    { x: element.clientWidth / 2, y: element.clientHeight / 2 });
}

function wheel(event: WheelEvent): void {
  const rect = surface.value?.getBoundingClientRect();
  if (props.disabled || !rect) return;
  event.preventDefault();
  const current = view.value;
  if (event.ctrlKey || event.metaKey) {
    const anchor = { x: event.clientX - rect.left, y: event.clientY - rect.top };
    view.value = zoomGraphAt(current, current.zoom * Math.exp(-event.deltaY * .01), anchor);
  } else {
    view.value = { zoom: current.zoom, panX: current.panX - event.deltaX, panY: current.panY - event.deltaY };
  }
}

function reveal(paneId: UUID): void {
  const element = surface.value, point = props.arrangement.positions.get(paneId);
  if (!element || !point) return;
  const current = view.value, start = graphToScreen(current, point);
  const end = graphToScreen(current, { x: point.x + GRAPH_NODE_WIDTH, y: point.y + GRAPH_NODE_HEIGHT });
  const margin = 8;
  const dx = Math.max(margin - start.x, 0) || Math.min(element.clientWidth - margin - end.x, 0);
  const dy = Math.max(margin - start.y, 0) || Math.min(element.clientHeight - margin - end.y, 0);
  if (dx || dy) view.value = { zoom: current.zoom, panX: current.panX + dx, panY: current.panY + dy };
}

onMounted(() => {
  fit();
  surface.value?.addEventListener('wheel', wheel, { passive: false });
});
onBeforeUnmount(() => surface.value?.removeEventListener('wheel', wheel));
</script>

<template>
  <section class="graph-placement" aria-label="自由配置">
    <div ref="surface" class="graph-canvas placement-viewport">
      <div class="graph-world" :style="worldStyle">
        <section v-for="{ workspace, frame } in frames" :key="workspace.workspace_id"
          class="placement-frame" :data-graph-workspace="workspace.workspace_id"
          :style="{ left: `${frame.x}px`, top: `${frame.y}px`, width: `${frame.width}px`, height: `${frame.height}px` }">
          <h3>{{ workspace.label || workspace.workspace_id.slice(0, 8) }}</h3>
        </section>
        <GraphPaneCard v-for="{ pane, point, location } in cards" :key="pane.pane_id"
          class="placement-card" :pane="pane" :disabled="disabled"
          :style="{ left: `${point.x}px`, top: `${point.y}px`, width: `${GRAPH_NODE_WIDTH}px`, height: `${GRAPH_NODE_HEIGHT}px` }"
          @click="emit('select', location)" @focus="reveal(pane.pane_id)" />
      </div>
      <GraphEdges :surface="surface" :workspaces="arrangement.workspaces" :settings="settings" :highlights="highlights" :layout="layout" />
    </div>
    <div class="placement-tools" role="group" aria-label="表示範囲">
      <button type="button" class="quiet" :disabled="disabled" @click="fit">全体を表示</button>
      <button type="button" class="quiet" :disabled="disabled" aria-label="縮小" @click="zoomBy(.8)">−</button>
      <button type="button" class="quiet" :disabled="disabled" aria-label="拡大" @click="zoomBy(1.25)">＋</button>
    </div>
  </section>
</template>

<style scoped>
.placement-viewport {
  position: relative;
  height: min(60vh, 35rem);
  min-height: 13rem;
  overflow: clip;
  background: var(--soda-bg, #282a36);
  outline: 1px solid var(--border);
  border-radius: .5rem;
}
.graph-world { position: absolute; inset: 0; transform-origin: 0 0; }
.placement-frame, .placement-card { position: absolute; }
.placement-frame { border: 1px solid var(--border); border-radius: .5rem; pointer-events: none; }
.placement-frame h3 {
  margin: 0;
  padding: 4px 10px;
  font-size: 16px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.placement-card {
  padding: 6px 10px;
  display: block;
  overflow: hidden;
  white-space: normal;
}
.placement-card :deep(strong), .placement-card :deep(small) { display: inline; }
.placement-card :deep(span) { margin-inline-start: .35em; }
.placement-tools { display: flex; gap: .5rem; margin-top: .75rem; }
</style>
