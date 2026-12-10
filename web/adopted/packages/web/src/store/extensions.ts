import type { NativeExtensionList } from "../extensions/nativeExtension.js";
import type { PackageReceipt } from "../../../../../src/extension-packages";
import type { ApprovalHistory, OperationRecord } from "../../../../../src/extensions";
import { defineStore } from "pinia";
import { ref } from "vue";

/** Native catalogue and operation state for the current local server. */
export const useExtensionsStore = defineStore("extensions", () => {
  const supported = ref<boolean | null>(null);
  const list = ref<NativeExtensionList | null>(null);
  const busy = ref<Set<string>>(new Set());
  const approvalHistory = ref<ApprovalHistory | null>(null);
  const operationUnknown = ref<Map<string,string>>(new Map());
  // Retain terminal receipts independently of settings/dialog lifetime.
  const operationResults = ref<Map<string,OperationRecord | PackageReceipt>>(new Map());
  function setResult(record: OperationRecord | PackageReceipt): void {
    const next = new Map(operationResults.value);
    next.delete(record.operation_id);
    while (next.size >= 32) next.delete(next.keys().next().value!);
    next.set(record.operation_id, record);
    operationResults.value = next;
  }
  function dismissResult(id: string): void {
    const next = new Map(operationResults.value);
    next.delete(id);
    operationResults.value = next;
  }
  function setUnknown(key:string,id:string|null):void {const next=new Map(operationUnknown.value);if(id===null)next.delete(key);else next.set(key,id);operationUnknown.value=next;}
  const loadFailed = ref(false);
  const dialogKey = ref<string | null>(null);
  const dismissedPending = ref<Set<string>>(new Set());

  function setList(next: NativeExtensionList): void {
    list.value = next;
    supported.value = true;
    loadFailed.value = false;
  }
  function setUnsupported(): void {
    list.value = null;
    supported.value = false;
    loadFailed.value = false;
  }
  function setLoadFailed(): void {
    list.value = null; supported.value = null; loadFailed.value = true;
  }
  function openApproval(key: string): void {
    dialogKey.value = key;
  }
  function closeApproval(): void {
    dialogKey.value = null;
  }
  function dismissPending(ids: readonly string[]): void {
    if (ids.length === 0) return;
    const next = new Set(dismissedPending.value);
    for (const id of ids) next.add(id);
    dismissedPending.value = next;
  }
  function clear(): void {
    dialogKey.value = null;
    approvalHistory.value = null;
    list.value = null;
    supported.value = null;
    loadFailed.value = false;
    busy.value = new Set();
  }
  function setBusy(key: string, on: boolean): void {
    const next = new Set(busy.value);
    if (on) next.add(key);
    else next.delete(key);
    busy.value = next;
  }

  return { supported, list, busy, approvalHistory, operationUnknown, operationResults, setResult, dismissResult, setUnknown, loadFailed, dialogKey, dismissedPending, setLoadFailed, setList, setUnsupported, clear, setBusy, openApproval, closeApproval, dismissPending };
});
