<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue';
import type { GraphArrangement, GraphLocation, GraphPosition, GraphWorkspaceFrame } from '../agent-graph';
import type { UUID } from '../protocol';
import { fitGraphView, frameAround, frameRectOf, graphToScreen, GRAPH_GRID, GRAPH_NODE_HEIGHT, GRAPH_NODE_WIDTH, snapToGrid, zoomGraphAt, type GraphViewport } from '../graph-viewport';
import GraphPaneCard from './GraphPaneCard.vue';
import { usePointerDrag } from './usePointerDrag';
import { captureMovement, worktreeMovementPoints, type GraphMovement, type GraphMoveScope } from '../graph-placement';

const props = defineProps<{
  arrangement: GraphArrangement;
  disabled: boolean;
  moving: boolean;
  recovering: boolean;
  passiveLoading: boolean;
}>();
const emit = defineEmits<{ select: [location: GraphLocation]; move: [intent: GraphMovement]; draft: [active: boolean] }>();
const surface = ref<HTMLDivElement>();
const view = shallowRef<GraphViewport>({ zoom: 1, panX: 0, panY: 0 });
const cards = computed(() => props.arrangement.workspaces.flatMap(workspace => workspace.tabs.flatMap(tab => tab.panes.flatMap(pane => {
  const location = { workspace_id: workspace.workspace_id, tab_id: tab.tab_id, pane_id: pane.pane_id };
  const point = props.arrangement.positions.get(pane.pane_id);
  return point ? [{ pane, location, point }] : [];
}))));
const frames = computed(() => props.arrangement.workspaces.flatMap(workspace => {
  const frame = props.arrangement.frames.get(workspace.workspace_id);
  return frame ? [{ workspace, frame: workspaceFrame(frame) }] : [];
}));
const worktreeOrigins = computed(() => new Map(props.arrangement.worktreeFrames.map(frame =>
  [frame.key, worktreeMovementPoints(props.arrangement, frame.key)] as const,
)));
const worktreeFrames = computed(() => {
  const workspaces = new Map(props.arrangement.workspaces.map(workspace => [workspace.workspace_id, workspace]));
  const displayedFrames = new Map(frames.value.map(({ workspace, frame }) => [workspace.workspace_id, frame]));
  return props.arrangement.worktreeFrames.map((original) => {
    const members = original.workspace_ids.flatMap(id => displayedFrames.get(id) ?? []);
    const moved = members.some(frame => frame !== props.arrangement.frames.get(frame.workspace_id));
    const preview = moved ? frameAround(members.map(graphRect)) : null;
    const frame = preview ? { x: preview.x, y: preview.y, width: preview.w, height: preview.h } : original;
    const first = original.workspace_ids[0]!;
    const label = workspaces.get(first)?.label || first.slice(0, 8);
    const movable = worktreeOrigins.value.get(original.key) !== undefined;
    return { key: original.key, label, count: original.workspace_ids.length, frame, movable };
  });
});
const worldStyle = computed(() => {
  const { panX, panY, zoom } = view.value;
  return { transform: `translate(${panX}px, ${panY}px) scale(${zoom})` };
});
const layout = computed(() => ({
  view: view.value, arrangement: props.arrangement, preview: preview.value, pending: pending.value,
}));
const drag = usePointerDrag();
const pointerHeld = ref(false);
const preview = shallowRef<ReadonlyMap<UUID, GraphPosition>>(new Map());
const pending = shallowRef<ReadonlyMap<UUID, GraphPosition>>(new Map());
watch(() => pointerHeld.value || preview.value.size > 0, active => emit('draft', active), { flush: 'sync' });
onBeforeUnmount(() => emit('draft', false));
let arrowTimer: ReturnType<typeof setTimeout> | undefined;
let suppressClick = false;
const arrows = {
  ArrowLeft: { x: -1, y: 0 },
  ArrowRight: { x: 1, y: 0 },
  ArrowUp: { x: 0, y: -1 },
  ArrowDown: { x: 0, y: 1 },
};

function displayed(point: GraphPosition): GraphPosition {
  return preview.value.get(point.pane_id) ?? pending.value.get(point.pane_id) ?? point;
}

type FrameBounds = Omit<GraphWorkspaceFrame, 'workspace_id'>;
function graphRect(frame: FrameBounds) {
  return { x: frame.x, y: frame.y, w: frame.width, h: frame.height };
}
function frameStyle(frame: FrameBounds) {
  return { left: `${frame.x}px`, top: `${frame.y}px`, width: `${frame.width}px`, height: `${frame.height}px` };
}

function workspaceFrame(original: GraphWorkspaceFrame): GraphWorkspaceFrame {
  if (!preview.value.size && !pending.value.size) return original;
  const members = cards.value.filter(card => card.location.workspace_id === original.workspace_id);
  if (!members.some(card => displayed(card.point) !== card.point)) return original;
  const rectangle = frameRectOf(members.map(card => displayed(card.point)));
  return rectangle
    ? { workspace_id: original.workspace_id, x: rectangle.x, y: rectangle.y, width: rectangle.w, height: rectangle.h }
    : original;
}

function clearPreview(): void {
  clearTimeout(arrowTimer);
  arrowTimer = undefined;
  preview.value = new Map();
}

function cancelDraft(): boolean {
  if (arrowTimer === undefined) return false;
  clearPreview();
  return true;
}

function sendMoves(moves: readonly GraphPosition[], scope?: GraphMoveScope): void {
  const changed = moves.some(({ pane_id, x, y }) => {
    const source = props.arrangement.positions.get(pane_id);
    return source && (source.x !== x || source.y !== y);
  });
  const intent = changed && captureMovement(props.arrangement, moves, scope);
  if (intent) {
    pending.value = new Map(moves.map(point => [point.pane_id, point]));
    emit('move', intent);
    void nextTick(() => {
      if (!props.moving) pending.value = new Map();
    });
  }
  clearPreview();
}

function beginDrag(event: PointerEvent, location?: GraphLocation, scope?: GraphMoveScope): void {
  if (props.disabled || event.button !== 0 || drag.active()) return;
  suppressClick = false;
  const pane = location?.pane_id;
  const target = event.currentTarget as HTMLElement;
  const origin = view.value;
  const origins = scope?.kind === 'worktree' ? worktreeOrigins.value.get(scope.key)
    : cards.value.filter(card => pane !== undefined ? card.pane.pane_id === pane
      : scope?.kind === 'workspace' && card.location.workspace_id === scope.id).map(card => card.point);
  if (!origins) return;
  pointerHeld.value = true;
  clearPreview();

  const movesAt = (event: PointerEvent, dx: number, dy: number): GraphPosition[] => {
    const round = event.altKey ? Math.round : snapToGrid;
    const x = dx / origin.zoom, y = dy / origin.zoom;
    return origins.map(point => ({
      pane_id: point.pane_id,
      x: scope === undefined ? round(point.x + x) : point.x + round(x),
      y: scope === undefined ? round(point.y + y) : point.y + round(y),
    }));
  };

  drag.start(event, target, {
    threshold: 4,
    onMove: (event, dx, dy) => {
      if (origins.length) preview.value = new Map(movesAt(event, dx, dy).map(point => [point.pane_id, point]));
      else view.value = { ...origin, panX: origin.panX + dx, panY: origin.panY + dy };
    },
    onEnd: (event, dx, dy) => {
      suppressClick = true;
      if (origins.length) sendMoves(movesAt(event, dx, dy), scope);
      pointerHeld.value = false;
    },
    onClick: () => {
      if (location) {
        // The browser can dispatch its click in a later task after touch release.
        suppressClick = true;
        if (!props.disabled) emit('select', location);
      }
      pointerHeld.value = false;
    },
    onCancel: () => {
      suppressClick = true;
      if (!origins.length) view.value = origin;
      clearPreview();
      pointerHeld.value = false;
    },
  });
  if (pane !== undefined) target.focus({ preventScroll: true });
}

function choose(event: MouseEvent, location: GraphLocation): void {
  if (event.detail !== 0 && suppressClick) {
    suppressClick = false;
    return;
  }
  if (!props.disabled) emit('select', location);
}

function nudge(event: KeyboardEvent, id: UUID): void {
  if (props.disabled || drag.active() || event.isComposing || event.ctrlKey || event.metaKey || event.altKey) return;
  const direction = Object.hasOwn(arrows, event.key) ? arrows[event.key as keyof typeof arrows] : undefined;
  const start = props.arrangement.positions.get(id);
  if (!direction || !start) return;
  event.preventDefault();
  event.stopPropagation();
  const current = displayed(start);
  const units = GRAPH_GRID * (event.shiftKey ? 5 : 1);
  const rows = new Map(preview.value);
  rows.set(id, {
    pane_id: id, x: snapToGrid(current.x) + direction.x * units, y: snapToGrid(current.y) + direction.y * units,
  });
  preview.value = rows;
  reveal(id);
  clearTimeout(arrowTimer);
  arrowTimer = setTimeout(() => sendMoves([...preview.value.values()]), 300);
}

watch(() => props.arrangement, () => {
  drag.cancel();
  clearPreview();
  pending.value = new Map();
  const focused = document.activeElement as HTMLElement | null;
  const id = focused?.dataset.graphPane as UUID | undefined;
  if (id && surface.value?.contains(focused)) void nextTick(() => reveal(id));
}, { flush: 'sync' });
watch(() => props.disabled, disabled => {
  if (!disabled) return;
  drag.cancel();
  clearPreview();
}, { flush: 'sync' });
watch([() => props.moving, () => props.recovering], ([moving, recovering]) => {
  if (!moving || recovering) pending.value = new Map();
});
defineExpose({ cancelDraft, layout, viewport: surface });


function fit(): void {
  const element = surface.value;
  if (!element) return;
  const rectangles = [...worktreeFrames.value, ...frames.value].map(({ frame }) => graphRect(frame));
  view.value = fitGraphView(rectangles, { w: element.clientWidth, h: element.clientHeight });
}

function zoomBy(factor: number): void {
  const element = surface.value;
  if (props.disabled || !element) return;
  view.value = zoomGraphAt(view.value, view.value.zoom * factor,
    { x: element.clientWidth / 2, y: element.clientHeight / 2 });
}

function wheel(event: WheelEvent): void {
  const rect = surface.value?.getBoundingClientRect();
  if (props.disabled || drag.active() || !rect) return;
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
  const position = displayed(point);
  const current = view.value, start = graphToScreen(current, position);
  const end = graphToScreen(current, { x: position.x + GRAPH_NODE_WIDTH, y: position.y + GRAPH_NODE_HEIGHT });
  const margin = 8;
  const dx = Math.max(margin - start.x, 0) || Math.min(element.clientWidth - margin - end.x, 0);
  const dy = Math.max(margin - start.y, 0) || Math.min(element.clientHeight - margin - end.y, 0);
  if (dx || dy) view.value = { zoom: current.zoom, panX: current.panX + dx, panY: current.panY + dy };
}

onMounted(() => {
  fit();
  surface.value?.addEventListener('wheel', wheel, { passive: false });
});
onBeforeUnmount(() => {
  clearPreview();
  surface.value?.removeEventListener('wheel', wheel);
});
</script>

<template>
  <section class="graph-placement" aria-label="自由配置">
    <div ref="surface" class="graph-canvas placement-viewport" @pointerdown.self="beginDrag($event)">
      <div class="graph-world" :style="worldStyle">
        <section v-for="{ key, label, count, frame, movable } in worktreeFrames" :key="key"
          class="placement-worktree" :data-graph-worktree="key" :style="frameStyle(frame)">
          <h3 :class="{ 'movable-heading': movable && !disabled }"
            @pointerdown.stop="movable && beginDrag($event, undefined, { kind: 'worktree', key })">
            <strong>{{ label }}</strong><span>worktree グループ・{{ count }} worktree</span>
            <span v-if="!movable">一括移動には全ペインの配置が必要です（最大64件）</span>
          </h3>
        </section>
        <section v-for="{ workspace, frame } in frames" :key="workspace.workspace_id"
          class="placement-frame" :data-graph-workspace="workspace.workspace_id"
          :style="frameStyle(frame)">
          <h3 @pointerdown.stop="beginDrag($event, undefined, { kind: 'workspace', id: workspace.workspace_id })">{{ workspace.label || workspace.workspace_id.slice(0, 8) }}</h3>
        </section>
        <GraphPaneCard v-for="{ pane, point, location } in cards" :key="pane.pane_id"
          class="placement-card" :pane="pane" :disabled="disabled && !moving && !passiveLoading"
          :aria-disabled="moving || passiveLoading || undefined"
          :style="{ left: `${displayed(point).x}px`, top: `${displayed(point).y}px`, width: `${GRAPH_NODE_WIDTH}px`, height: `${GRAPH_NODE_HEIGHT}px` }"
          @pointerdown.stop="beginDrag($event, location)" @keydown="nudge($event, pane.pane_id)"
          @click="choose($event, location)" @focus="drag.active() || reveal(pane.pane_id)" />
      </div>
    </div>
    <div class="placement-tools" role="group" aria-label="表示範囲">
      <button type="button" class="quiet" :disabled="disabled && !passiveLoading"
        :aria-disabled="passiveLoading || undefined" @click="!disabled && fit()">全体を表示</button>
      <button type="button" class="quiet" :disabled="disabled && !passiveLoading"
        :aria-disabled="passiveLoading || undefined" aria-label="縮小" @click="zoomBy(.8)">−</button>
      <button type="button" class="quiet" :disabled="disabled && !passiveLoading"
        :aria-disabled="passiveLoading || undefined" aria-label="拡大" @click="zoomBy(1.25)">＋</button>
    </div>
  </section>
</template>

<style scoped>
.placement-viewport {
  position: relative;
  height: min(60vh, 35rem);
  min-height: 13rem;
  overflow: clip;
  touch-action: none;
  user-select: none;
  background: var(--soda-bg, #282a36);
  outline: 1px solid var(--border);
  border-radius: .5rem;
}
.graph-world { position: absolute; inset: 0; transform-origin: 0 0; pointer-events: none; }
.placement-worktree, .placement-frame, .placement-card { position: absolute; }
.placement-worktree { border: 2px solid var(--border); border-radius: .5rem; pointer-events: none; }
.placement-worktree h3 { display: flex; gap: .5rem; align-items: center; margin: 0; padding: 4px 10px; font-size: 16px; white-space: nowrap; overflow: hidden; }
.placement-worktree .movable-heading { pointer-events: auto; cursor: grab; }
.placement-worktree strong { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
.placement-worktree span { font-weight: normal; font-size: .78em; }
.placement-frame { border: 1px solid var(--border); border-radius: .5rem; pointer-events: none; }
.placement-frame h3 {
  pointer-events: auto;
  cursor: grab;
  margin: 0;
  padding: 4px 10px;
  font-size: 16px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.placement-card {
  pointer-events: auto;
  padding: 6px 10px;
  display: block;
  overflow: hidden;
  white-space: normal;
}
.placement-card :deep(strong), .placement-card :deep(small) { display: inline; }
.placement-card :deep(span) { margin-inline-start: .35em; }
.placement-tools { display: flex; gap: .5rem; margin-top: .75rem; }
</style>
