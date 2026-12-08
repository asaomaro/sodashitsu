import type { Client } from '../src/client';
import type { DisplayTarget } from '../src/agent-display';
import type { CodexChildren } from '../src/codex-children';
import type { ConversationSource } from '../src/agent-conversation';
import type { SubagentSnapshot } from '../src/agent-subagents';

export interface SubagentOwner { pane: DisplayTarget; instance: string; source: ConversationSource; current(): boolean }
export interface SubagentDeps {
  client: Pick<Client, 'connectionId' | 'readAgentSubagents' | 'readCodexSubagents'>;
  resolve(pane: string): SubagentOwner | null;
  demand(key: string, pane: string | null): void;
  replace(pane: string, instance: string | null, value: SubagentSnapshot | CodexChildren | null): void;
}
/** One physical read until settled; a round visits every visible parent before sleeping. */
export class NativeSubagents {
  private wanted: string[] = []; private active = false; private generation = 0; private index = 0;
  private inFlight = false; private timer: ReturnType<typeof setTimeout> | undefined;
  private cancel: (() => void) | undefined;
  constructor(private readonly deps: SubagentDeps) {}
  setDemand(ids: readonly string[], active: boolean): void {
    const next = active ? [...new Set(ids)].slice(0, 64) : [];
    if (active === this.active && next.length === this.wanted.length && next.every((id,i) => id === this.wanted[i])) return;
    const old = this.wanted; this.active = active; this.wanted = next; this.generation++; this.index = 0; clearTimeout(this.timer); this.cancel?.();
    for (const id of old) if (!next.includes(id)) { this.deps.demand(`subagents:${id}`, null); this.deps.replace(id, null, null); }
    for (const id of next) if (!old.includes(id)) this.deps.demand(`subagents:${id}`, id);
    this.pump();
  }
  invalidate(id: string): void {
    if (!this.wanted.includes(id)) return;
    this.generation++; this.index = 0; this.cancel?.(); clearTimeout(this.timer); this.deps.replace(id, null, null); this.pump();
  }
  close(): void { this.setDemand([], false); }
  private pump(): void {
    if (this.inFlight || !this.active || !this.wanted.length || !this.deps.client.connectionId) return;
    if (this.index >= this.wanted.length) { this.index = 0; this.timer = setTimeout(() => this.pump(), 2000); return; }
    const id = this.wanted[this.index++]!, owner = this.deps.resolve(id), generation = this.generation, connection = this.deps.client.connectionId;
    if (!owner) { this.deps.replace(id, null, null); this.pump(); return; }
    const current = () => this.active && this.generation === generation && this.deps.client.connectionId === connection && this.wanted.includes(id) && owner.current();
    let cancel!: () => void; const cancelled = new Promise<void>(resolve => { cancel = resolve; }); this.cancel = cancel;
    this.inFlight = true;
    void (owner.source.kind === 'claude' ? this.deps.client.readAgentSubagents(owner.pane, current, cancelled) : this.deps.client.readCodexSubagents(owner.pane, owner.source, current)).then(value => { if (current()) this.deps.replace(id, owner.instance, value); })
      .catch(() => { if (current()) this.deps.replace(id, null, null); })
      .finally(() => { if (this.cancel === cancel) this.cancel = undefined; this.inFlight = false; this.pump(); });
  }
}
