// Viewport geometry from Sodashitsu client-core at 176b20258b2082fa92b70abebc07e08e3023caef.
import type { GraphPoint, GraphRect } from './graph-edge-geometry';

export const GRAPH_GRID = 20;
export const GRAPH_ZOOM_MIN = 0.25;
export const GRAPH_ZOOM_MAX = 2;
/** ノードの既定の大きさ（世界の px）。 */
export const GRAPH_NODE_WIDTH = 200;
export const GRAPH_NODE_HEIGHT = 80;

export interface GraphViewport {
  zoom: number;
  panX: number;
  panY: number;
}

/** グリッドへ吸着する（-0 を返さない）。 */
export function snapToGrid(v: number, grid = GRAPH_GRID): number {
  return Math.round(v / grid) * grid + 0;
}

export function clampZoom(zoom: number): number {
  if (!Number.isFinite(zoom)) return 1;
  return Math.min(GRAPH_ZOOM_MAX, Math.max(GRAPH_ZOOM_MIN, zoom));
}

export function graphToScreen(view: GraphViewport, p: GraphPoint): GraphPoint {
  return { x: p.x * view.zoom + view.panX, y: p.y * view.zoom + view.panY };
}

export function screenToGraph(view: GraphViewport, p: GraphPoint): GraphPoint {
  return { x: (p.x - view.panX) / view.zoom, y: (p.y - view.panY) / view.zoom };
}

/** `anchor`（画面の座標。ホイールの位置）を動かさずにズームする。 */
export function zoomGraphAt(view: GraphViewport, zoom: number, anchor: GraphPoint): GraphViewport {
  const next = clampZoom(zoom);
  const world = screenToGraph(view, anchor);
  return { zoom: next, panX: anchor.x - world.x * next, panY: anchor.y - world.y * next };
}

/** 全体表示: すべての矩形が `size`（画面の px）に余白つきで収まる表示。矩形が無ければ等倍・原点。ズームは 1 を超えない。 */
export function fitGraphView(
  rects: readonly GraphRect[],
  size: { w: number; h: number },
  padding = 40,
): GraphViewport {
  if (rects.length === 0) return { zoom: 1, panX: 0, panY: 0 };
  const minX = Math.min(...rects.map((r) => r.x));
  const minY = Math.min(...rects.map((r) => r.y));
  const maxX = Math.max(...rects.map((r) => r.x + r.w));
  const maxY = Math.max(...rects.map((r) => r.y + r.h));
  const availW = Math.max(1, size.w - padding * 2);
  const availH = Math.max(1, size.h - padding * 2);
  const zoom = clampZoom(
    Math.min(1, availW / Math.max(1, maxX - minX), availH / Math.max(1, maxY - minY)),
  );
  const cx = (minX + maxX) / 2;
  const cy = (minY + maxY) / 2;
  return { zoom, panX: size.w / 2 - cx * zoom, panY: size.h / 2 - cy * zoom };
}
