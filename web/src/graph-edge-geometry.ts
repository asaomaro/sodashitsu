// Edge placement from Sodashitsu client-core at 176b20258b2082fa92b70abebc07e08e3023caef.
/** 同じ 2 つのノードを結ぶ線どうしの間隔（世界の px）。 */
export const PARALLEL_LINK_GAP = 14;

export interface GraphPoint {
  x: number;
  y: number;
}
export interface GraphRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export function rectCenter(r: GraphRect): GraphPoint {
  return { x: r.x + r.w / 2, y: r.y + r.h / 2 };
}

/** 矩形の中心から `toward` へ向かう半直線と、矩形の縁の交点。`toward` が中心と同じなら中心。 */
export function borderPoint(r: GraphRect, toward: GraphPoint): GraphPoint {
  const c = rectCenter(r);
  const dx = toward.x - c.x;
  const dy = toward.y - c.y;
  if (dx === 0 && dy === 0) return c;
  const sx = dx === 0 ? Infinity : r.w / 2 / Math.abs(dx);
  const sy = dy === 0 ? Infinity : r.h / 2 / Math.abs(dy);
  const s = Math.min(sx, sy);
  return { x: c.x + dx * s, y: c.y + dy * s };
}

export interface EdgeGeometry {
  start: GraphPoint;
  end: GraphPoint;
  /** 中点（回数のチップを置く）。 */
  mid: GraphPoint;
  /** 元の中心から先の中心への向き（単位ベクトル）。ノードが重なって縁の点が逆順になっても、線の先の印はこの向きを向く。 */
  dir: GraphPoint;
}

/**
 * 線の経路（直線）。ノードの縁から縁へ。`offset` は同じ 2 つのノードを結ぶ線をずらす段数（`parallelOffsets`）で、
 * 向きに依らずノードの組の同じ側へずらす（行きと帰りの線が重ならない）。
 */
export function edgeGeometry(from: GraphRect, to: GraphRect, offset = 0): EdgeGeometry {
  const a = rectCenter(from);
  const b = rectCenter(to);
  // ずらす向き: 組の順（左上が先）で決めた向きの法線。行きと帰りで同じ法線を使い、offset の符号で分ける。
  const [p, q] = a.x < b.x || (a.x === b.x && a.y <= b.y) ? [a, b] : [b, a];
  const len = Math.hypot(q.x - p.x, q.y - p.y) || 1;
  const nx = -(q.y - p.y) / len;
  const ny = (q.x - p.x) / len;
  const shift = offset * PARALLEL_LINK_GAP;
  const a2 = { x: a.x + nx * shift, y: a.y + ny * shift };
  const b2 = { x: b.x + nx * shift, y: b.y + ny * shift };
  const shiftedFrom = { ...from, x: from.x + nx * shift, y: from.y + ny * shift };
  const shiftedTo = { ...to, x: to.x + nx * shift, y: to.y + ny * shift };
  const start = borderPoint(shiftedFrom, b2);
  const end = borderPoint(shiftedTo, a2);
  const dlen = Math.hypot(b.x - a.x, b.y - a.y);
  const dir =
    dlen === 0 ? { x: 1, y: 0 } : { x: (b.x - a.x) / dlen + 0, y: (b.y - a.y) / dlen + 0 };
  return { start, end, mid: { x: (start.x + end.x) / 2, y: (start.y + end.y) / 2 }, dir };
}

/**
 * 同じ 2 つのノード（向きを問わない）を結ぶ線ごとのずらしの段数。1 本なら 0、2 本なら -0.5・0.5、3 本なら -1・0・1。
 * 順は与えた線の順。
 */
export function parallelOffsets(
  links: readonly { id: string; from: string; to: string }[],
): Map<string, number> {
  const groups = new Map<string, string[]>();
  for (const l of links) {
    const pair = l.from < l.to ? `${l.from}\u0000${l.to}` : `${l.to}\u0000${l.from}`;
    const ids = groups.get(pair) ?? [];
    ids.push(l.id);
    groups.set(pair, ids);
  }
  const out = new Map<string, number>();
  for (const ids of groups.values()) ids.forEach((id, i) => out.set(id, i - (ids.length - 1) / 2));
  return out;
}

export type EdgeHeadShape = "triangle" | "diamond" | "circle";
/** 線の先の印の大きさ（世界の px）。 */
export const EDGE_HEAD_SIZE = 10;

/**
 * 線の先の印（design「線の種類の見た目」: トリガ ▶・監督 ◆・承認の代理 ●）。`end` を先端に、`start` から来る向きで描く SVG の path と、
 * 線を止める点（`lineEnd`。印と線が重ならない）。SVG の marker の色は線の色に追従しない（context-stroke がブラウザで揃わない）ので path で描く。
 */
export function edgeHead(
  start: GraphPoint,
  end: GraphPoint,
  shape: EdgeHeadShape,
  size = EDGE_HEAD_SIZE,
  /** 印の向き（単位ベクトル。`edgeGeometry` の `dir`）。省けば start→end。 */
  dir?: GraphPoint,
): { d: string; lineEnd: GraphPoint } {
  const len = Math.hypot(end.x - start.x, end.y - start.y);
  const ux = dir ? dir.x : len === 0 ? 1 : (end.x - start.x) / len;
  const uy = dir ? dir.y : len === 0 ? 0 : (end.y - start.y) / len;
  const nx = -uy;
  const ny = ux;
  const at = (back: number, side: number): GraphPoint => ({
    x: end.x - ux * back + nx * side,
    y: end.y - uy * back + ny * side,
  });
  const fmt = (p: GraphPoint): string => `${round2(p.x)} ${round2(p.y)}`;
  if (shape === "triangle") {
    const c1 = at(size, size / 2);
    const c2 = at(size, -size / 2);
    return { d: `M ${fmt(end)} L ${fmt(c1)} L ${fmt(c2)} Z`, lineEnd: at(size, 0) };
  }
  if (shape === "diamond") {
    const l = size * 1.4;
    return {
      d: `M ${fmt(end)} L ${fmt(at(l / 2, size / 2))} L ${fmt(at(l, 0))} L ${fmt(at(l / 2, -size / 2))} Z`,
      lineEnd: at(l, 0),
    };
  }
  const r = size / 2;
  const c = at(r, 0);
  return {
    d: `M ${round2(c.x - r)} ${round2(c.y)} A ${r} ${r} 0 1 0 ${round2(c.x + r)} ${round2(c.y)} A ${r} ${r} 0 1 0 ${round2(c.x - r)} ${round2(c.y)} Z`,
    lineEnd: at(size, 0),
  };
}

function round2(v: number): number {
  return Math.round(v * 100) / 100 + 0;
}

// The local graph gets each rectangle from the displayed button.
export function fittedEdgeGeometry(from: GraphRect, to: GraphRect, offset = 0): EdgeGeometry {
  const edge = edgeGeometry(from, to, offset);
  const start = borderPoint(from, edge.start);
  const end = borderPoint(to, edge.end);
  return {
    start, end,
    mid: { x: (start.x + end.x) / 2, y: (start.y + end.y) / 2 },
    dir: edge.dir,
  };
}
