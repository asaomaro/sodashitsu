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


// Workspace frame geometry from the fixed client-core graph layout.
const FRAME_HEADING = GRAPH_GRID * 2;
const FRAME_PADDING = GRAPH_GRID;
const FRAME_MIN_WIDTH = 320;

export function frameRectOf(points: readonly GraphPoint[]): GraphRect | null {
  return frameAround(points.map(({ x, y }) => ({ x, y, w: GRAPH_NODE_WIDTH, h: GRAPH_NODE_HEIGHT })));
}

export function frameAround(rectangles: readonly GraphRect[]): GraphRect | null {
  if (rectangles.length === 0) return null;
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const rectangle of rectangles) {
    minX = Math.min(minX, rectangle.x);
    minY = Math.min(minY, rectangle.y);
    maxX = Math.max(maxX, rectangle.x + rectangle.w);
    maxY = Math.max(maxY, rectangle.y + rectangle.h);
  }
  const x = minX - FRAME_PADDING;
  const y = minY - FRAME_HEADING;
  const right = maxX + FRAME_PADDING;
  const bottom = maxY + FRAME_PADDING;
  return { x, y, w: Math.max(right - x, FRAME_MIN_WIDTH), h: bottom - y };
}
