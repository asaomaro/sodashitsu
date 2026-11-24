<script setup lang="ts">
import { computed, onBeforeUnmount, shallowRef, watch } from 'vue';
import type { GraphWorkspace } from '../agent-graph';
import type { GraphForkOrigin } from '../graph-fork-origins';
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
  forkOrigins: readonly GraphForkOrigin[];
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
          names.set(pane.pane_id, pane.label ?? '');
        }
      }
    }
  }
  return names;
});
function displayName(id: UUID): string {
  const label = names.value.get(id);
  const short = id.slice(0, 8);
  return label ? `${label} (${short})` : short;
}
const links = computed(() => props.settings?.links.filter(link =>
  names.value.has(link.from) && names.value.has(link.to)) ?? []);
const measuredPanes = computed(() => new Set([
  ...links.value.flatMap(link => [link.from, link.to]),
  ...props.forkOrigins.flatMap(origin => [origin.source_pane_id, origin.child_pane_id]),
]));
interface GraphMeasurements {
  links: Map<UUID, GraphRect>;
  forks: Map<UUID, { node: GraphRect; area: GraphRect }>;
}
const measurements = shallowRef<GraphMeasurements>({ links: new Map(), forks: new Map() });
let observer: ResizeObserver | undefined;
let frame: number | undefined;
let layoutGeneration = 0;
let scheduleMeasure: (() => void) | undefined;
let stopDialogWatch: (() => void) | undefined;

function disconnect(): void {
  layoutGeneration++;
  observer?.disconnect();
  observer = undefined;
  stopDialogWatch?.();
  stopDialogWatch = undefined;
  scheduleMeasure = undefined;
  if (frame !== undefined) {
    cancelAnimationFrame(frame);
    frame = undefined;
  }
}

function clippedRect(rect: DOMRect, origin: DOMRect, viewport?: DOMRect, dialog?: DOMRect): GraphRect | undefined {
  const left = Math.max(rect.left, viewport?.left ?? rect.left, dialog?.left ?? rect.left);
  const right = Math.min(rect.right, viewport?.right ?? rect.right, dialog?.right ?? rect.right);
  const top = Math.max(rect.top, viewport?.top ?? rect.top, dialog?.top ?? rect.top);
  const bottom = Math.min(rect.bottom, viewport?.bottom ?? rect.bottom, dialog?.bottom ?? rect.bottom);
  if (left < right && top < bottom) {
    return { x: left - origin.left, y: top - origin.top, w: right - left, h: bottom - top };
  }
}

function observeLayout(): void {
  disconnect();
  measurements.value = { links: new Map(), forks: new Map() };
  const surface = props.surface;
  const viewport = props.viewport;
  if (!surface || !measuredPanes.value.size) return;
  const current = layoutGeneration;
  const dialog = props.forkOrigins.length ? surface.closest('dialog') : null;
  const linkedPanes = measuredPanes.value;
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
      const dialogClip = dialog?.getBoundingClientRect();
      const measured: GraphMeasurements = { links: new Map(), forks: new Map() };
      for (const [id, node] of nodes) {
        if (!surface.contains(node)) continue;
        const rect = node.getBoundingClientRect();
        const limit = viewport?.contains(node) ? clip : undefined;
        const link = clippedRect(rect, origin, limit);
        if (link) measured.links.set(id, link);
        if (dialogClip) {
          const fork = clippedRect(rect, origin, limit, dialogClip);
          const area = clippedRect(dialogClip, origin, limit);
          if (fork && area) measured.forks.set(id, { node: fork, area });
        }
      }
      measurements.value = measured;
    });
  };
  if (typeof ResizeObserver === 'function') {
    observer = new ResizeObserver(schedule);
    observer.observe(surface);
    if (viewport) observer.observe(viewport);
    if (dialog) observer.observe(dialog);
    for (const node of nodes.values()) observer.observe(node);
  }
  if (dialog) {
    // Content above the canvas can move it while the scrolling dialog keeps its size.
    for (const child of dialog.children) {
      if (child !== surface) observer?.observe(child);
    }
    const children = new MutationObserver(changes => {
      for (const { addedNodes, removedNodes } of changes) {
        for (const child of removedNodes) if (child instanceof Element) observer?.unobserve(child);
        for (const child of addedNodes) if (child instanceof Element && child !== surface) observer?.observe(child);
      }
      schedule();
    });
    children.observe(dialog, { childList: true });
    dialog.addEventListener('scroll', schedule, { passive: true });
    stopDialogWatch = () => {
      children.disconnect();
      dialog.removeEventListener('scroll', schedule);
    };
  }
  scheduleMeasure = schedule;
  schedule();
}

function traceEdge(a: GraphRect, b: GraphRect, shape: EdgeHeadShape, offset?: number, minimumLength = 0) {
  const { start, end, dir, mid } = fittedEdgeGeometry(a, b, offset);
  const length = Math.hypot(end.x - start.x, end.y - start.y);
  const tail = length < minimumLength
    ? { x: end.x - dir.x * minimumLength, y: end.y - dir.y * minimumLength }
    : start;
  const head = edgeHead(tail, end, shape, Math.min(EDGE_HEAD_SIZE, Math.max(length, minimumLength) * .65), dir);
  return {
    d: `M ${tail.x} ${tail.y} L ${head.lineEnd.x} ${head.lineEnd.y}`,
    head: head.d,
    labelX: mid.x,
    labelY: mid.y - 6,
  };
}

const edges = computed(() => {
  const offsets = parallelOffsets(links.value);
  return links.value.flatMap(link => {
    const kind = link.rule.kind;
    const [from, to] = kind === 'supervise' ? [link.to, link.from] : [link.from, link.to];
    const a = measurements.value.links.get(from), b = measurements.value.links.get(to);
    if (!a || !b) return [];
    return [{
      id: link.id, from, to, kind, ...traceEdge(a, b, shapes[kind], offsets.get(link.id)),
      result: props.highlights.get(link.id),
      thick: link.rule.kind === 'trigger' && link.rule.output_lines !== null
        || link.rule.kind === 'approval' && link.rule.mode === 'delegate',
      paused: props.settings?.paused === true || link.paused,
    }];
  });
});

function pairKey(from: UUID, to: UUID): string {
  return from < to ? `${from}/${to}` : `${to}/${from}`;
}

function forkMarkPosition(node: GraphRect, area: GraphRect) {
  // Even a small visible part of the child can identify the source by its short ID.
  const width = Math.min(area.w, Math.max(node.w, 112));
  return {
    x: Math.min(node.x, area.x + area.w - width),
    y: Math.max(area.y, Math.min(node.y, area.y + area.h - 18)),
    w: width,
  };
}

const forks = computed(() => {
  if (!props.forkOrigins.length) return [];
  const deliveryCounts = new Map<string, number>();
  for (const link of links.value) {
    const key = pairKey(link.from, link.to);
    deliveryCounts.set(key, (deliveryCounts.get(key) ?? 0) + 1);
  }
  return props.forkOrigins.flatMap(({ source_pane_id: from, child_pane_id: to }) => {
    const a = measurements.value.forks.get(from), b = measurements.value.forks.get(to);
    if (!b) return [];
    const shared = deliveryCounts.get(pairKey(from, to));
    return [{
      from, to, position: forkMarkPosition(b.node, b.area),
      source: displayName(from),
      child: displayName(to),
      sourceLabel: names.value.get(from),
      trace: a && traceEdge(a.node, b.node, 'triangle', shared ? (shared + 1) / 2 : 0, EDGE_HEAD_SIZE + 6),
    }];
  });
});
const forkTraces = computed(() => forks.value.filter(fork => fork.trace !== undefined));
const forkMarks = computed(() => forks.value.filter(fork => fork.trace === undefined));

watch([() => props.surface, () => props.viewport, () => props.workspaces, measuredPanes], observeLayout,
  { flush: 'post', immediate: true });
watch(() => props.layout, () => scheduleMeasure?.(), { flush: 'post' });
onBeforeUnmount(disconnect);
</script>

<template>
  <svg v-if="edges.length || forkTraces.length" class="graph-edges" aria-hidden="true" focusable="false">
    <g v-for="edge in edges" :key="edge.id" :data-graph-edge="edge.id"
      :data-graph-from="edge.from" :data-graph-to="edge.to" :data-graph-kind="edge.kind"
      :data-graph-result="edge.result"
      :data-graph-paused="edge.paused" :class="[`line-${edge.kind}`, { paused: edge.paused, thick: edge.thick }]">
      <path class="shaft" :d="edge.d" />
      <path class="head" :d="edge.head" />
      <text v-if="edge.result" class="result-name" :x="edge.labelX" :y="edge.labelY">{{ graphRunLabels[edge.result] }}</text>
    </g>
    <g v-for="fork in forkTraces" :key="fork.to" class="line-fork" :data-graph-fork-from="fork.from" :data-graph-fork-to="fork.to">
      <path class="shaft" :d="fork.trace?.d" />
      <path class="head" :d="fork.trace?.head" />
      <text class="result-name" :x="fork.trace?.labelX" :y="fork.trace?.labelY">fork</text>
    </g>
  </svg>
  <span v-for="fork in forkMarks" :key="fork.to" class="graph-fork-mark" aria-hidden="true"
    :data-graph-fork-mark="fork.to" :style="{ left: `${fork.position.x}px`, top: `${fork.position.y}px`, maxWidth: `${fork.position.w}px` }">
    <span class="graph-fork-mark-id">fork 元 {{ fork.from.slice(0, 8) }}</span>
    <span v-if="fork.sourceLabel" class="graph-fork-mark-name">{{ fork.sourceLabel }}</span>
  </span>
  <ul v-if="edges.length" class="graph-edge-descriptions" aria-label="現在の連携線">
    <li v-for="edge in edges" :key="edge.id">
      {{ displayName(edge.from) }} → {{ displayName(edge.to) }}、{{ graphLinkKindName[edge.kind] }}{{ edge.paused ? '、一時停止中' : '' }}
      {{ edge.result ? `、${graphRunLabels[edge.result]}` : '' }}
    </li>
  </ul>
  <ul v-if="forks.length" class="graph-edge-descriptions" aria-label="現在の会話の分岐">
    <li v-for="fork in forks" :key="fork.to">{{ fork.source }} から {{ fork.child }} へ分岐</li>
  </ul>
</template>

<style scoped>
.graph-edges { position: absolute; inset: 0; width: 100%; height: 100%; overflow: visible; pointer-events: none; }
.graph-edges g { --edge-color: var(--soda-fg, #f8f8f2); }
.graph-edges .line-supervise { --edge-color: var(--soda-state-done, #50fa7b); }
.graph-edges .line-approval { --edge-color: var(--soda-warn-fg, #ffb86c); }
.graph-edges .line-fork { --edge-color: var(--soda-state-idle, #8b9ed5); }
.shaft, .head { stroke: var(--edge-color); }
.shaft { fill: none; stroke-width: 2px; }
.head { fill: var(--edge-color); }
.line-supervise .shaft { stroke-dasharray: 8 5; }
.line-fork .shaft { stroke-dasharray: 6 4; stroke-width: 1.5px; }
.graph-fork-mark {
  position: absolute; display: flex; gap: .35em; pointer-events: none; overflow: hidden; white-space: nowrap;
  box-sizing: border-box; padding: 1px 4px; height: 18px; line-height: 14px;
  border-radius: 3px; border: 1px solid var(--soda-state-idle, #8b9ed5);
  background: var(--soda-bg, #282a36); color: var(--soda-fg, #f8f8f2); font-size: 11px;
}
.graph-fork-mark-id { flex: none; }
.graph-fork-mark-name { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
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
