import { computed, ref, watch } from "vue";
import { defineStore } from "pinia";
import { loadViewerTabs, type ViewerTab } from "@sodashitsu/protocol";
import type { ViewerCatalogPort } from '../../../../../candidate/web-preferences';
import { useMachinesStore } from "./machines.js";
import { useViewStore } from "./view.js";
export const useViewerTabsStore = defineStore("viewerTabs", () => {
  const tabs = ref<ViewerTab[]>([]),
    available = ref(false),
    selected = ref<Record<string, string | null>>({});
  const machines = useMachinesStore(),
    view = useViewStore();
  const scope = computed(() => JSON.stringify([machines.selectedId, view.workspaceId]));
  const visible = computed(() =>
    tabs.value.filter(
      (t) => t.machineId === machines.selectedId && t.workspaceId === view.workspaceId,
    ).reverse(),
  );
  let catalog:ViewerCatalogPort|undefined, unobserve:(()=>void)|undefined, catalogGeneration=0, selectionGeneration=0, scopeGeneration=0;
  watch(scope,()=>{selectionGeneration++;scopeGeneration++;},{flush:"sync"});
  view.onWorkSelected((workspaceId) => {
    selectionGeneration++;
    selected.value[JSON.stringify([machines.selectedId, workspaceId])] = null;
  });
  const active = computed(() => visible.value.find((t) => t.id === selected.value[scope.value]));
  function bindCatalog(next:ViewerCatalogPort|undefined) {
    catalogGeneration++;unobserve?.();unobserve=undefined;catalog=next;
    tabs.value=[];available.value=false;selected.value={};selectionGeneration++;
    if(next){const owner=catalogGeneration;unobserve=next.observe(rows=>{if(owner!==catalogGeneration)return;if(available.value!==(rows!==null)){selectionGeneration++;scopeGeneration++;}available.value=rows!==null;if(rows!==null)tabs.value=loadViewerTabs(rows);});}
  }
  function owner():ViewerCatalogPort {if(!catalog)throw new Error("操作元のSodashitsuに接続していません");return catalog;}
  function validLabel(label:string):string {const value=label.trim();if(!value || value.length>120 || /[\u0000-\u001f\u007f-\u009f]/u.test(value))throw new Error("invalid label");return value;}
  async function refresh() { owner().refresh(); }
  function captureScope():()=>boolean {
    const owner=catalogGeneration, scopeStamp=scopeGeneration;
    return ()=>owner===catalogGeneration && scopeStamp===scopeGeneration && available.value;
  }
  function captureContext():()=>boolean {
    const owner=catalogGeneration, selection=selectionGeneration, currentScope=scope.value;
    return ()=>owner===catalogGeneration && selection===selectionGeneration && currentScope===scope.value && available.value;
  }
  function select(id: string | null) {
    selectionGeneration++;selected.value[scope.value] = id;
  }
  async function create(p: Omit<ViewerTab, "id">) {
    if(p.kind!=="web-preview" && p.kind!=="desktop" && p.kind!=="vscode")throw new Error("viewer unavailable");
    const target=owner(),generation=catalogGeneration,selection=selectionGeneration,selectedScope=scope.value;
    const tab:ViewerTab={...p,id:crypto.randomUUID(),label:validLabel(p.label)};
    const rows=await target.mutate(rows=>{
      if(rows.length>=128 || rows.some(row=>row.id===tab.id))throw new Error("viewer limit or duplicate");
      return [...rows,tab];
    });
    if(catalog!==target||generation!==catalogGeneration)throw new Error("outcome unknown");
    const saved=rows.find(row=>row.id===tab.id);if(!saved)throw new Error("outcome unknown");
    if(scope.value===selectedScope && scope.value===JSON.stringify([p.machineId,p.workspaceId]) && selection===selectionGeneration){selectionGeneration++;selected.value[selectedScope]=saved.id;}
    return saved;
  }
  async function remove(id: string) {
    const target=owner(),generation=catalogGeneration;
    await target.mutate(rows=>{if(!rows.some(t=>t.id===id))throw new Error("viewer not found");return rows.filter(t=>t.id!==id);});
    if(catalog!==target||generation!==catalogGeneration)throw new Error("outcome unknown");
  }
  async function rename(id: string, label: string) {
    const target=owner(),generation=catalogGeneration,value=validLabel(label);
    await target.mutate(rows=>{const row=rows.find(t=>t.id===id);if(!row)throw new Error("viewer not found");return rows.map(t=>t.id===id?{...t,label:value}:t);});
    if(catalog!==target||generation!==catalogGeneration)throw new Error("outcome unknown");
  }
  async function move(id: string, targetId: string) {
    if(id===targetId)return;
    const target=owner(),generation=catalogGeneration;
    await target.mutate(rows=>{
      const from=rows.findIndex(t=>t.id===id),to=rows.findIndex(t=>t.id===targetId);
      if(from<0||to<0)throw new Error("viewer not found");
      if(rows[from]!.machineId!==rows[to]!.machineId||rows[from]!.workspaceId!==rows[to]!.workspaceId)throw new Error("viewer target changed");
      const result=[...rows], [item]=result.splice(from,1);result.splice(to,0,item!);return result;
    });
    if(catalog!==target||generation!==catalogGeneration)throw new Error("outcome unknown");
  }
  return { tabs, visible, active, available, captureScope, captureContext, bindCatalog, refresh, select, create, remove, move, rename };
});
