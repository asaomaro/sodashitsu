import type { ConnectionPort } from "@sodashitsu/client-core";
import type { TermEntry, TerminalRegistry } from "./TerminalRegistry.js";

/**
 * 端末の要素（`TermEntry.element`）を、どこに載せるかを 1 か所で決める（20261008-graph-first の X4・X8。PR2a）。
 *
 * 端末は pane ごとに 1 つで、要素は DOM の 1 か所にしか置けない。載せる先は 2 つ:
 * - 基本画面の `TerminalPane`（入れ物は `mountBase` で届ける）。
 * - グラフの上の窓（`attachToWindow` で入れ物を渡す）。窓が持っている間、基本画面の `TerminalPane` は要素を持たない（付けない・外さない）。
 *
 * `registry` の `acquire`/`release` は、基本画面（"base"）と窓（"window"）の 2 者で数える。窓だけが使っている端末も、LRU（容量 24）に捨てられない。
 *
 * **要素を移す操作は、同期の 1 つの作業で終える**（移す → 描き直し → 呼び側がフォーカスを置き直す）。`display/focusDrop.ts` の見回りは、フォーカスが `body` に
 * 落ちた状態を `setTimeout`・`setInterval` で見るので、同じ作業の中でフォーカスを付け直せば、`body` を見せない（`withDisplayChange` と同じ流儀。守りのファイルは変えない）。
 * 戻した先が `inert` の基本画面のときは、`focus()` は効かない（呼び側が、グラフのノードなど、戻す先を決める）。
 */
export interface BaseMount {
  /** 基本画面の `TerminalPane` の、端末を入れる箱。 */
  mount: HTMLElement;
  /** 端末の入力欄の `tabIndex` を、選んでいる pane だけ 0 にする（`TerminalPane.syncTabStop`）。 */
  syncTabStop(): void;
}

export interface TerminalHostOptions {
  registry: TerminalRegistry;
  /** 窓のための購読（`pane.subscribe`）に使う。無ければ購読しない（テスト）。 */
  conn?: Pick<ConnectionPort, "request">;
  /** 購読の行数の予備（端末を作ったときの値が無いとき）。 */
  getScrollbackLines: () => number;
}

export class TerminalHost {
  private readonly bases = new Map<string, BaseMount>();
  /** 窓が持っている端末（pane → 窓の入れ物）。 */
  private readonly windows = new Map<string, HTMLElement>();

  constructor(private readonly opts: TerminalHostOptions) {}

  /** 窓が、その pane の端末の要素を持っているか。 */
  heldByWindow(paneId: string): boolean {
    return this.windows.has(paneId);
  }

  /**
   * 基本画面の `TerminalPane` が端末を借りる。要素は、窓が持っていなければ入れ物へ載せる。返した `entry` は `unmountBase` まで使える。
   */
  mountBase(paneId: string, base: BaseMount): TermEntry {
    const entry = this.opts.registry.acquire(paneId, "base");
    this.bases.set(paneId, base);
    if (!this.windows.has(paneId)) {
      const moved = entry.element.parentElement !== base.mount;
      base.mount.appendChild(entry.element);
      if (moved) this.repaint(entry);
    }
    return entry;
  }

  /** 基本画面の `TerminalPane` が外れる。要素を外すのは、基本画面に載っているときだけ（窓が持っていれば触らない）。 */
  unmountBase(paneId: string, base: BaseMount): void {
    // Defer detach/release to a microtask so that synchronous Vue tree reparenting
    // (e.g. splitting a pane from `pane` to `split(a, b)`) seamlessly transfers ownership
    // to the new `mountBase` without firing `onHidden` / `bridge.hide` or blanking the canvas.
    queueMicrotask(() => {
      if (this.bases.get(paneId) !== base) return;
      this.bases.delete(paneId);
      const entry = this.opts.registry.get(paneId);
      if (entry && !this.windows.has(paneId) && entry.element.parentElement === base.mount) entry.element.remove();
      this.opts.registry.release(paneId, "base");
    });
  }

  /**
   * 端末の要素を窓の入れ物へ移す。基本画面に載っていれば、そこから外れる（`appendChild` が親を替える）。その pane が基本画面に無くても（別の tab・別の workspace）、
   * 窓が端末を借りる。移した直後に描き直す。同じ pane を既に持っているなら、入れ物だけを替える。
   */
  attachToWindow(paneId: string, container: HTMLElement): TermEntry {
    const entry = this.opts.registry.acquire(paneId, "window");
    this.windows.set(paneId, container);
    // 既に窓の中にあるとき（再接続の後の直結し直し）は動かさない（`appendChild` は、同じ親の中でも要素を付け直し、フォーカスを `body` に落とす）。
    if (entry.element.parentElement !== container) {
      container.appendChild(entry.element);
      this.repaint(entry);
    }
    return entry;
  }

  /**
   * 端末の要素を窓から返す。基本画面の `TerminalPane` がその pane を載せていればそこへ、無ければ要素を外す（端末の実体は残る。購読も外さない。X4）。
   * 窓の持ち主を手放す。持っていなければ何もしない。
   */
  detachFromWindow(paneId: string): void {
    if (!this.windows.delete(paneId)) return;
    const entry = this.opts.registry.get(paneId);
    const base = this.bases.get(paneId);
    if (entry) {
      if (base) {
        base.mount.appendChild(entry.element);
        base.syncTabStop();
        this.repaint(entry);
      } else entry.element.remove();
    }
    this.opts.registry.release(paneId, "window");
  }

  /** 窓のために、その pane の購読を送る（今の接続でまだ購読していないときだけ）。基本画面に載っている pane は、`ViewSync` が送る。 */
  ensureSubscribed(paneId: string): void {
    const { registry, conn } = this.opts;
    if (!conn) return;
    for (const id of registry.takePendingSubscriptions([paneId])) {
      // 作ったときの値を使う（`ViewSync` と同じ。xterm の容量と求める行数を食い違わせない）。
      const scrollbackLines = registry.get(id)?.scrollback ?? this.opts.getScrollbackLines();
      void conn.request("pane.subscribe", { paneId: id, scrollbackLines }).catch(() => undefined);
    }
  }

  /** 窓が持っている pane の一覧（再接続の後に、購読と直結をし直すため）。 */
  windowPaneIds(): string[] {
    return [...this.windows.keys()];
  }

  /** 要素を移した後、WebGL の描画が切れないよう全行を描き直す。 */
  private repaint(entry: TermEntry): void {
    const overlay = captureBufferOverlay(entry.term);
    let cleaned = false;
    let renderDisposable: { dispose(): void } | null = null;
    let fallbackTimer: ReturnType<typeof setTimeout> | null = null;
    const cleanup = (): void => {
      if (cleaned) return;
      cleaned = true;
      renderDisposable?.dispose();
      renderDisposable = null;
      if (fallbackTimer !== null) {
        clearTimeout(fallbackTimer);
        fallbackTimer = null;
      }
      if (!overlay) return;
      if (typeof requestAnimationFrame === "function") {
        requestAnimationFrame(() => requestAnimationFrame(() => overlay.remove()));
      } else {
        overlay.remove();
      }
    };
    if (overlay) {
      if (typeof entry.term.onRender === "function") {
        renderDisposable = entry.term.onRender(() => cleanup());
      }
      fallbackTimer = setTimeout(cleanup, 250);
    }
    try {
      entry.term.refresh(0, Math.max(0, entry.term.rows - 1));
    } catch {
      cleanup();
    }
  }
}

const ANSI_FALLBACK = [
  "#000000", "#cd3131", "#0dbc79", "#e5e510", "#2472c8", "#bc3fbc", "#11a8cd", "#e5e5e5",
  "#666666", "#f14c4c", "#23d18b", "#f5f543", "#3b8eea", "#d670d6", "#29b8db", "#ffffff",
] as const;

const THEME_ANSI_KEYS = [
  "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
  "brightBlack", "brightRed", "brightGreen", "brightYellow", "brightBlue", "brightMagenta", "brightCyan", "brightWhite",
] as const;

function paletteColor(index: number, theme: Record<string, string | undefined>): string {
  if (index >= 0 && index < 16) {
    const key = THEME_ANSI_KEYS[index];
    return (key && theme[key]) || ANSI_FALLBACK[index]!;
  }
  if (index >= 16 && index <= 231) {
    const n = index - 16;
    const r = Math.floor(n / 36);
    const g = Math.floor((n % 36) / 6);
    const b = n % 6;
    const toByte = (v: number) => (v === 0 ? 0 : 55 + v * 40);
    return `rgb(${toByte(r)},${toByte(g)},${toByte(b)})`;
  }
  if (index >= 232 && index <= 255) {
    const v = 8 + (index - 232) * 10;
    return `rgb(${v},${v},${v})`;
  }
  return theme.foreground || "#f8f8f2";
}

function rgbColor(packed: number): string {
  return `rgb(${(packed >> 16) & 255},${(packed >> 8) & 255},${packed & 255})`;
}

/**
 * DOM 移動直後は WebGL canvas の前面バッファが空になるため、現在の xterm バッファを
 * 2D canvas に同期描画して被せ、WebGL の再描画完了まで 1 フレームも空白を見せない。
 */
function captureBufferOverlay(term: TermEntry["term"]): HTMLElement | null {
  if (typeof document === "undefined") return null;
  const host = term.element?.querySelector(".xterm-screen") as HTMLElement | null;
  if (!host) return null;
  const w = host.clientWidth || parseFloat(host.style.width) || 0;
  const h = host.clientHeight || parseFloat(host.style.height) || 0;
  if (w <= 0 || h <= 0) return null;
  const active = term.buffer?.active;
  if (!active || typeof active.getLine !== "function") return null;
  const dpr = typeof window !== "undefined" && window.devicePixelRatio ? Math.min(window.devicePixelRatio, 2) : 1;
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(w * dpr));
  canvas.height = Math.max(1, Math.round(h * dpr));
  canvas.style.cssText = `position:absolute;left:0;top:0;width:${w}px;height:${h}px;pointer-events:none;z-index:20;`;
  const ctx = canvas.getContext("2d");
  if (!ctx) return null;
  ctx.scale(dpr, dpr);
  const theme = (term.options?.theme ?? {}) as Record<string, string | undefined>;
  const defaultBg = theme.background || "#1e1e2e";
  const defaultFg = theme.foreground || "#f8f8f2";
  ctx.fillStyle = defaultBg;
  ctx.fillRect(0, 0, w, h);
  const cols = Math.max(1, term.cols);
  const rows = Math.max(1, term.rows);
  const cellW = w / cols;
  const cellH = h / rows;
  const fontSize = term.options?.fontSize ?? 14;
  const fontFamily = term.options?.fontFamily ?? "monospace";
  const padY = Math.max(0, (cellH - fontSize) * 0.5);
  ctx.textBaseline = "top";
  const cell = typeof active.getNullCell === "function" ? active.getNullCell() : undefined;
  for (let y = 0; y < rows; y++) {
    const line = active.getLine(active.viewportY + y);
    if (!line) continue;
    const py = y * cellH;
    for (let x = 0; x < cols; x++) {
      const c = line.getCell(x, cell);
      if (!c) continue;
      const width = c.getWidth();
      if (width <= 0) continue;
      let fg = c.isFgRGB() ? rgbColor(c.getFgColor()) : c.isFgPalette() ? paletteColor(c.getFgColor(), theme) : defaultFg;
      let bg = c.isBgRGB() ? rgbColor(c.getBgColor()) : c.isBgPalette() ? paletteColor(c.getBgColor(), theme) : defaultBg;
      if (c.isInverse()) [fg, bg] = [bg, fg];
      const px = x * cellW;
      if (bg !== defaultBg) {
        ctx.fillStyle = bg;
        ctx.fillRect(px, py, width * cellW + 0.5, cellH + 0.5);
      }
      const ch = c.getChars();
      if (ch && ch !== " " && ch !== "\t") {
        ctx.font = `${c.isBold() ? "bold " : ""}${fontSize}px ${fontFamily}`;
        ctx.fillStyle = fg;
        ctx.fillText(ch, px, py + padY);
      }
    }
  }
  host.appendChild(canvas);
  return canvas;
}
