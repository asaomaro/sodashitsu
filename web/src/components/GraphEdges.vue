<script setup lang="ts">
import { computed, onBeforeUnmount, shallowRef, watch } from 'vue';
import type { GraphWorkspace } from '../agent-graph';
import {
  EDGE_HEAD_SIZE, edgeHead, fittedEdgeGeometry, parallelOffsets,
  type EdgeHeadShape, type GraphRect,
} from '../graph-edge-geometry';
import { graphLinkKindName, type GraphLinkKind, type GraphLinks } from '../graph-links';
import { graphRunLabels, type GraphRun } from '../graph-history';
import type { UUID } from '../protocol';

const props = defineProps<{
  surface?: HTMLElement;
  viewport?: HTMLElement;
  layout?: object;
  workspaces: readonly GraphWorkspace[];
  settings?: GraphLinks;
  highlights: ReadonlyMap<UUID, GraphRun['result']>;
}>();
const shapes: Record<GraphLinkKind, EdgeHeadShape> = {
  trigger: 'triangle', supervise: 'diamond', approval: 'circle',
};
const names = computed(() => {
  const names = new Map<UUID, string>();
  for (const workspace of props.workspaces) {
    for (const tab of workspace.tabs) {
      for (const pane of tab.panes) {
        if (pane.kind === 'terminal') {
          const short = pane.pane_id.slice(0, 8);
          names.set(pane.pane_id, pane.label ? `${pane.label} (${short})` : short);
        }
      }
    }
  }
  return names;
});
const links = computed(() => props.settings?.links.filter(link =>
  names.value.has(link.from) && names.value.has(link.to)) ?? []);
const rectangles = shallowRef(new Map<UUID, GraphRect>());
let observer: ResizeObserver | undefined;
let frame: number | undefined;
let layoutGeneration = 0;
let scheduleMeasure: (() => void) | undefined;

function disconnect(): void {
  layoutGeneration++;
  observer?.disconnect();
  observer = undefined;
  scheduleMeasure = undefined;
  if (frame !== undefined) {
    cancelAnimationFrame(frame);
    frame = undefined;
  }
}

function observeLayout(): void {
  disconnect();
  rectangles.value = new Map();
  const surface = props.surface;
  const viewport = props.viewport;
  if (!surface || !links.value.length) return;
  const current = layoutGeneration;
  const linkedPanes = new Set(links.value.flatMap(link => [link.from, link.to]));
  const nodes = new Map<UUID, Element>();
  for (const node of surface.querySelectorAll<HTMLElement>('button[data-graph-pane]')) {
    const id = node.dataset.graphPane as UUID | undefined;
    if (id && linkedPanes.has(id)) nodes.set(id, node);
  }
  const schedule = (): void => {
    if (current !== layoutGeneration || frame !== undefined) return;
    frame = requestAnimationFrame(() => {
      frame = undefined;
      const origin = surface.getBoundingClientRect();
      const clip = viewport?.getBoundingClientRect();
      const measured = new Map<UUID, GraphRect>();
      for (const [id, node] of nodes) {
        if (!surface.contains(node)) continue;
        const rect = node.getBoundingClientRect();
        const limit = clip && viewport?.contains(node) ? clip : rect;
        const left = Math.max(rect.left, limit.left), right = Math.min(rect.right, limit.right);
        const top = Math.max(rect.top, limit.top), bottom = Math.min(rect.bottom, limit.bottom);
        if (left < right && top < bottom) {
          measured.set(id, {
            x: left - origin.left, y: top - origin.top,
            w: right - left, h: bottom - top,
          });
        }
      }
      rectangles.value = measured;
    });
  };
  if (typeof ResizeObserver === 'function') {
    observer = new ResizeObserver(schedule);
    observer.observe(surface);
    if (viewport) observer.observe(viewport);
    for (const node of nodes.values()) observer.observe(node);
  }
  scheduleMeasure = schedule;
  schedule();
}

const edges = computed(() => {
  const offsets = parallelOffsets(links.value);
  return links.value.flatMap(link => {
    const kind = link.rule.kind;
    const [from, to] = kind === 'supervise' ? [link.to, link.from] : [link.from, link.to];
    const a = rectangles.value.get(from), b = rectangles.value.get(to);
    if (!a || !b) return [];
    const { start, end, dir } = fittedEdgeGeometry(a, b, offsets.get(link.id));
    const length = Math.hypot(end.x - start.x, end.y - start.y);
    const head = edgeHead(start, end, shapes[kind], Math.min(EDGE_HEAD_SIZE, length * .65), dir);
    const d = `M ${start.x} ${start.y} L ${head.lineEnd.x} ${head.lineEnd.y}`;
    return [{
      id: link.id, from, to, kind, d, head: head.d,
      result: props.highlights.get(link.id),
      labelX: (start.x + end.x) / 2,
      labelY: (start.y + end.y) / 2 - 6,
      thick: link.rule.kind === 'trigger' && link.rule.output_lines !== null
        || link.rule.kind === 'approval' && link.rule.mode === 'delegate',
      paused: props.settings?.paused === true || link.paused,
    }];
  });
});

watch([() => props.surface, () => props.viewport, links], observeLayout, { flush: 'post', immediate: true });
watch(() => props.layout, () => scheduleMeasure?.(), { flush: 'post' });
onBeforeUnmount(disconnect);
</script>

<template>
  <svg v-if="edges.length" class="graph-edges" aria-hidden="true" focusable="false">
    <g v-for="edge in edges" :key="edge.id" :data-graph-edge="edge.id"
      :data-graph-from="edge.from" :data-graph-to="edge.to" :data-graph-kind="edge.kind"
      :data-graph-result="edge.result"
      :data-graph-paused="edge.paused" :class="[`line-${edge.kind}`, { paused: edge.paused, thick: edge.thick }]">
      <path class="shaft" :d="edge.d" />
      <path class="head" :d="edge.head" />
      <text v-if="edge.result" class="result-name" :x="edge.labelX" :y="edge.labelY">{{ graphRunLabels[edge.result] }}</text>
    </g>
  </svg>
  <ul v-if="edges.length" class="graph-edge-descriptions" aria-label="現在の連携線">
    <li v-for="edge in edges" :key="edge.id">
      {{ names.get(edge.from) }} → {{ names.get(edge.to) }}、{{ graphLinkKindName[edge.kind] }}{{ edge.paused ? '、一時停止中' : '' }}
      {{ edge.result ? `、${graphRunLabels[edge.result]}` : '' }}
    </li>
  </ul>
</template>

<style scoped>
.graph-edges { position: absolute; inset: 0; width: 100%; height: 100%; overflow: visible; pointer-events: none; }
.graph-edges g { --edge-color: var(--soda-fg, #f8f8f2); }
.graph-edges .line-supervise { --edge-color: var(--soda-state-done, #50fa7b); }
.graph-edges .line-approval { --edge-color: var(--soda-warn-fg, #ffb86c); }
.shaft, .head { stroke: var(--edge-color); }
.shaft { fill: none; stroke-width: 2px; }
.head { fill: var(--edge-color); }
.line-supervise .shaft { stroke-dasharray: 8 5; }
.line-approval .shaft { stroke-dasharray: 2 4; stroke-linecap: round; }
.line-approval.thick .shaft { stroke-dasharray: 1 6; }
.thick .shaft { stroke-width: 4px; }
.paused { opacity: .45; }
.graph-edges g[data-graph-result] { opacity: 1; }
.graph-edges g[data-graph-result="sent"] { --edge-color: var(--soda-state-done, #50fa7b); }
.graph-edges g[data-graph-result="waiting"] { --edge-color: var(--soda-warn-fg, #ffb86c); }
.graph-edges g[data-graph-result="failed"] { --edge-color: var(--soda-danger-fg, #ff5555); }
.graph-edges g[data-graph-result] .shaft {
  stroke-width: 5px;
  animation: result-emphasis 320ms ease-out;
}
.result-name {
  fill: var(--edge-color); stroke: var(--soda-bg, #282a36); stroke-width: 3px;
  paint-order: stroke; font-weight: 700; font-size: 12px; text-anchor: middle;
}
@keyframes result-emphasis {
  from { opacity: .5; }
  to { opacity: 1; }
}
@media (prefers-reduced-motion: reduce) {
  .graph-edges g[data-graph-result] .shaft { animation: none; }
}
.graph-edge-descriptions {
  position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%);
  white-space: nowrap; margin: 0; padding: 0;
}
</style>
