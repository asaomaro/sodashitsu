import { shallowRef, ref, type ShallowRef, type Ref } from 'vue';
import { MachineClient } from '../src/machine-client';
import { machineIntent, type MachineCatalog, type MachineChange } from '../src/machine-model';
import { MachineOperations, type MachineOperation } from '../src/machine-operations';
import type { UUID } from '../src/protocol';

/** One owner per root login. Never bind management to the selected remote machine. */
export interface NativeMachines {
  readonly catalog: ShallowRef<MachineCatalog | null>;
  readonly ready: Ref<boolean>;
  readonly error: Ref<string>;
  readonly records: ShallowRef<readonly MachineOperation[]>;
  refresh(): Promise<void>;
  /** Root monitor supplies validated catalog events; null revokes readiness. */
  observe(catalog: MachineCatalog | null): void;
  invalidate(): void;
  change(change: MachineChange, label: string): boolean;
  status(id: UUID): boolean;
  cancel(id: UUID): boolean;
  resetLogin(): void;
  dispose(): void;
}

export function createNativeMachines(client = new MachineClient()): NativeMachines {
  const catalog = shallowRef<MachineCatalog | null>(null), ready = ref(false), error = ref('');
  const records = shallowRef<readonly MachineOperation[]>([]);
  let generation = 0, disposed = false;
  let pending: { controller: AbortController; promise: Promise<void> } | null = null;
  const operations = new MachineOperations(client, () => { records.value = operations.records; });
  function invalidate() {
    generation++;
    pending?.controller.abort();
    pending = null;
    catalog.value = null;
    ready.value = false;
  }
  function observe(value: MachineCatalog | null) {
    if (disposed) return;
    invalidate();
    catalog.value = value;
    ready.value = value !== null;
    if (value) error.value = '';
  }
  function settled(controller: AbortController): void {
    if (pending?.controller === controller) pending = null;
  }
  function refresh(): Promise<void> {
    if (disposed) return Promise.resolve();
    if (pending) return pending.promise;
    const current = ++generation, controller = new AbortController();
    const promise = (async () => {
      try {
        const result = await Promise.resolve().then(() => client.catalog(controller.signal));
        if (disposed || current !== generation) return;
        catalog.value = result; ready.value = true; error.value = '';
      } catch {
        if (disposed || current !== generation) return;
        catalog.value = null; ready.value = false;
        error.value = '外部接続を取得できません。接続先サーバーの対応状況を確認してください。';
      } finally {
        settled(controller);
      }
    })();
    pending = { controller, promise };
    return promise;
  }
  return {
    catalog, ready, error, records, refresh, invalidate, observe,
    change(change, label) {
      if (disposed || !ready.value || !catalog.value) return false;
      try {
        const intent = machineIntent(catalog.value, crypto.randomUUID(), change);
        return operations.change(intent, label);
      } catch { error.value = '入力内容を確認してください。'; return false; }
    },
    status(id) { return !disposed && operations.status(id, () => { void refresh(); }); },
    cancel(id) { return !disposed && operations.cancel(id); },
    resetLogin() { invalidate(); operations.clear(); error.value = ''; },
    dispose() { disposed = true; invalidate(); operations.clear(); },
  };
}
