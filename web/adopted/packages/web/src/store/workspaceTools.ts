import { defineStore } from "pinia";
import { reactive } from "vue";
import type { WorkspaceRealm } from "../../../../../candidate/native-composition";
type Draft = { text: string; loaded: string; version: string };
type Selection = { path: string; line: number; commit: string };
type Bucket = { drafts: Record<string, Draft>; selection: Record<string, Selection>; leases: number };
const MAX_REALMS = 64;
export const useWorkspaceToolsStore = defineStore("workspaceTools", () => {
  const buckets = reactive<Record<string, Bucket>>({});
  function forRealm(realm: WorkspaceRealm) {
    const key = realm.kind === 'local' ? 'local' : `scope/${realm.scopeId}`;
    if (!buckets[key]) {
      if (Object.keys(buckets).length >= MAX_REALMS) {
        const evict = Object.keys(buckets).find(id => {
          const candidate = buckets[id]!;
          return candidate.leases === 0 && Object.keys(candidate.drafts).length === 0;
        });
        if (evict === undefined) throw new Error('workspace_realm_limit');
        delete buckets[evict];
      }
      buckets[key] = { drafts: {}, selection: {}, leases: 0 };
    }
    const bucket = buckets[key]!;
    bucket.leases++;
    let released = false;
    return {
      drafts: bucket.drafts,
      forTab(id: string) { return bucket.selection[id] ?? (bucket.selection[id] = { path: "", line: 1, commit: "" }); },
      release() { if (!released) { released = true; bucket.leases--; } },
    };
  }
  function hasDrafts() { return Object.values(buckets).some(bucket => Object.keys(bucket.drafts).length > 0); }
  function reset() { for (const key of Object.keys(buckets)) delete buckets[key]; }
  return { forRealm, hasDrafts, reset };
});
