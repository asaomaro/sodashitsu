import type { DirectTerminal as Terminal } from "../../../../../src/direct-terminal.js";

export interface WebglAddonLike {
  activate(terminal: Terminal): void;
  dispose(): void;
  onContextLoss(listener: () => void): { dispose(): void };
}

export interface RendererPoolOptions {
  capacity: number;
  createWebglAddon?: () => WebglAddonLike;
}

/**
 * DirectTerminal uses synchronous Canvas2D rendering directly from server Snapshots,
 * so WebGL context allocation is no longer required. Kept as a lightweight pool for tests/callers.
 */
export class RendererPool {
  private readonly capacity: number;
  private readonly createWebglAddon: (() => WebglAddonLike) | undefined;
  private readonly active = new Map<string, WebglAddonLike>();

  constructor(opts: RendererPoolOptions) {
    this.capacity = opts.capacity;
    this.createWebglAddon = opts.createWebglAddon;
  }

  tryAcquire(paneId: string, term: Terminal): boolean {
    if (!this.createWebglAddon) return false;
    if (this.active.has(paneId)) return true;
    if (this.active.size >= this.capacity) return false;
    const addon = this.createWebglAddon();
    const onLoss = addon.onContextLoss(() => this.release(paneId));
    try {
      term.loadAddon(addon);
    } catch {
      onLoss.dispose();
      return false;
    }
    this.active.set(paneId, addon);
    return true;
  }

  release(paneId: string): void {
    const addon = this.active.get(paneId);
    if (!addon) return;
    this.active.delete(paneId);
    addon.dispose();
  }

  isUsingWebgl(paneId: string): boolean {
    return this.active.has(paneId);
  }

  get size(): number {
    return this.active.size;
  }
}
