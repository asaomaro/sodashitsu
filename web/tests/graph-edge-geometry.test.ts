import { describe, expect, it } from "vitest";
import { borderPoint, edgeGeometry, edgeHead, fittedEdgeGeometry, parallelOffsets, PARALLEL_LINK_GAP } from "../src/graph-edge-geometry";

describe("線の経路", () => {
  const left = { x: 0, y: 0, w: 200, h: 80 };
  const right = { x: 400, y: 0, w: 200, h: 80 };

  it("borderPoint は中心から向かう先の縁の点", () => {
    expect(borderPoint(left, { x: 1000, y: 40 })).toEqual({ x: 200, y: 40 });
    expect(borderPoint(left, { x: 100, y: -500 })).toEqual({ x: 100, y: 0 });
    expect(borderPoint(left, { x: 100, y: 40 })).toEqual({ x: 100, y: 40 });
  });

  it("ノードの縁から縁へ、中点つき", () => {
    expect(edgeGeometry(left, right)).toEqual({
      start: { x: 200, y: 40 },
      end: { x: 400, y: 40 },
      mid: { x: 300, y: 40 },
      dir: { x: 1, y: 0 },
    });
  });

  it("ずらしは向きに依らず同じ側へ（行きと帰りが重ならない）", () => {
    const go = edgeGeometry(left, right, 0.5);
    const back = edgeGeometry(right, left, -0.5);
    expect(go.mid.y - 40).toBeCloseTo(PARALLEL_LINK_GAP / 2);
    expect(back.mid.y - 40).toBeCloseTo(-PARALLEL_LINK_GAP / 2);
    expect(go.start.x).toBe(200);
    expect(back.start.x).toBe(400);
  });

  it("parallelOffsets は同じ組（向きを問わない）の線を中央に振り分ける", () => {
    const m = parallelOffsets([
      { id: "l1", from: "a", to: "b" },
      { id: "l2", from: "b", to: "a" },
      { id: "l3", from: "a", to: "c" },
      { id: "l4", from: "a", to: "b" },
    ]);
    expect(Object.fromEntries(m)).toEqual({ l1: -1, l2: 0, l4: 1, l3: 0 });
  });
});

describe("edgeHead", () => {
  it("三角は先端が end、線は印の根元で止まる（向きは start から）", () => {
    const h = edgeHead({ x: 0, y: 0 }, { x: 100, y: 0 }, "triangle", 10);
    expect(h.d).toBe("M 100 0 L 90 5 L 90 -5 Z");
    expect(h.lineEnd).toEqual({ x: 90, y: 0 });
  });
  it("菱形は 1.4 倍の長さ、丸は直径ぶん手前で線を止める", () => {
    const d = edgeHead({ x: 0, y: 0 }, { x: 0, y: 100 }, "diamond", 10);
    expect(d.lineEnd).toEqual({ x: 0, y: 86 });
    expect(d.d.startsWith("M 0 100 L")).toBe(true);
    const c = edgeHead({ x: 0, y: 0 }, { x: 100, y: 0 }, "circle", 10);
    expect(c.lineEnd).toEqual({ x: 90, y: 0 });
    expect(c.d).toBe("M 90 0 A 5 5 0 1 0 100 0 A 5 5 0 1 0 90 0 Z");
  });
  it("始点と終点が同じでも数が壊れない", () => {
    const h = edgeHead({ x: 5, y: 5 }, { x: 5, y: 5 }, "triangle", 10);
    expect(h.d).not.toMatch(/NaN/);
  });
});

describe("重なったノードの線の先の印", () => {
  it("ノードが重なって縁の点が逆順になっても、印は元→先の向き（中心から中心）を向く", () => {
    const from = { x: 0, y: 0, w: 200, h: 80 };
    const to = { x: 50, y: 0, w: 200, h: 80 };
    const g = edgeGeometry(from, to);
    expect(g.start.x).toBeGreaterThan(g.end.x); // 縁の点は逆順になる
    expect(g.dir).toEqual({ x: 1, y: 0 });
    const h = edgeHead(g.start, g.end, "triangle", 10, g.dir);
    // 先端は end、根元は end より元の側（-x）
    expect(h.d.startsWith(`M ${g.end.x} ${g.end.y} L ${g.end.x - 10} `)).toBe(true);
    expect(h.lineEnd).toEqual({ x: g.end.x - 10, y: g.end.y });
  });
});

it("斜めに離れた表示中の短い矩形でも、複数の線は実際の縁から縁へ接続する", () => {
  const from = { x: 20, y: 70, w: 110, h: 32 };
  const to = { x: 185, y: 10, w: 75, h: 25 };
  const fits = (rect: typeof from, point: { x: number; y: number }) => {
    const xs = [point.x - rect.x, rect.x + rect.w - point.x];
    const ys = [point.y - rect.y, rect.y + rect.h - point.y];
    expect(Math.min(...xs, ...ys)).toBeCloseTo(0, 8);
  };
  const first = fittedEdgeGeometry(from, to, -2.5);
  const second = fittedEdgeGeometry(from, to, 2.5);
  for (const edge of [first, second]) {
    fits(from, edge.start);
    fits(to, edge.end);
  }
  expect(first.start).not.toEqual(second.start);
  expect(first.end).not.toEqual(second.end);
});
