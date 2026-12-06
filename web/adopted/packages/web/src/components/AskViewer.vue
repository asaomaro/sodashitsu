<script lang="ts">
export type AskViewKey = "submit" | "prev" | "next";
export type AskViewStatus = "pending" | "ready" | "failed";
</script>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import { QuestionArtifactFrame } from "../../../../../src/question-artifact-frame";
import type { AskViewLoaded } from "../ask/mediaUrl.js";

const props = defineProps<{ items: readonly AskViewLoaded[]; paneName: string; dark?: boolean }>();
const emit = defineEmits<{
  key: [key: AskViewKey];
  status: [value: { items: readonly AskViewLoaded[]; index: number; status: AskViewStatus }];
}>();
const active = ref(0), stage = ref<HTMLElement | null>(null);
const item = computed(() => props.items[active.value]);
const label = computed(() => `pane『${props.paneName}』の成果物（隔離表示）`);
let frame: QuestionArtifactFrame | undefined, generation = 0;
const ticket = ref(0);
function focusHeading(): void {
  stage.value?.closest('dialog')?.querySelector<HTMLElement>('[data-ask-origin]')?.focus();
}
watch(() => props.items, () => { active.value = 0; }, { flush: 'sync' });
watch([() => props.items, active, () => props.dark], async ([items, index, dark], _, cleanup) => {
  const epoch = ++generation;
  ticket.value = epoch;
  frame?.close(); frame = undefined;
  const current = () => generation === epoch && props.items === items && active.value === index;
  const report = (status: AskViewStatus) => { if (current()) emit('status', { items, index, status }); };
  cleanup(() => { if (generation === epoch) generation++; frame?.close(); frame = undefined; });
  report('pending');
  const selected = items[index];
  if (!selected) { report('failed'); return; }
  if (selected.kind === 'image') { if (!selected.url) report('failed'); return; }
  if (selected.text === undefined) { report('failed'); return; }
  await nextTick();
  if (!current()) return;
  if (selected.kind === 'text') { report('ready'); return; }
  if (!stage.value || (selected.kind !== 'markdown' && selected.kind !== 'html')) { report('failed'); return; }
  frame = new QuestionArtifactFrame(stage.value, selected.kind, selected.text, {
    dark: dark ?? true,
    pending: () => report('pending'),
    rendered: () => report('ready'),
    action: action => { if (!current()) return; if (action === 'escape') focusHeading(); else emit('key', 'submit'); },
    navigation: action => { if (current()) emit('key', action); },
    failure: (_reason, wasFocused) => { if (!current()) return; report('failed'); if (wasFocused) focusHeading(); },
  });
  const element = stage.value.querySelector('iframe');
  if (element) { element.classList.add('ask-viewer-frame'); element.setAttribute('data-ask-view-frame', ''); }
}, { immediate: true, flush: 'sync' });
onBeforeUnmount(() => { generation++; frame?.close(); frame = undefined; });
async function imageEvent(event: Event, status: AskViewStatus): Promise<void> {
  const element = event.currentTarget as HTMLImageElement;
  const epoch = Number(element.dataset.ticket), items = props.items, index = active.value;
  const current = () => epoch === generation && element.isConnected && props.items === items && active.value === index;
  if (!current()) return;
  if (status === 'ready') {
    try { await element.decode(); } catch { status = 'failed'; }
  }
  if (current()) emit('status', { items, index, status });
}
function pick(i: number): void { active.value = i; }
function onTabKey(ev: KeyboardEvent): void {
  const n = props.items.length;
  const to = ev.key === 'ArrowRight' ? (active.value + 1) % n : ev.key === 'ArrowLeft' ? (active.value + n - 1) % n :
    ev.key === 'Home' ? 0 : ev.key === 'End' ? n - 1 : -1;
  if (to < 0) return;
  ev.preventDefault(); active.value = to;
  void nextTick(() => (document.getElementById(`ask-view-tab-${to}`) as HTMLElement | null)?.focus());
}
</script>

<template>
  <section class="ask-viewer" aria-label="成果物">
    <p class="ask-viewer-label" data-ask-view-label>{{ label }}</p>
    <div v-if="items.length > 1" class="ask-viewer-tabs" role="tablist" aria-label="成果物の一覧" @keydown="onTabKey">
      <button v-for="(it, i) in items" :id="`ask-view-tab-${i}`" :key="i" type="button" role="tab"
        class="ask-viewer-tab" :aria-selected="i === active" :tabindex="i === active ? 0 : -1" data-ask-view-tab @click="pick(i)">{{ it.title }}</button>
    </div>
    <div ref="stage" class="ask-viewer-stage" role="tabpanel" data-ask-view-stage>
      <template v-if="item">
        <pre v-if="item.kind === 'text'" class="ask-viewer-text" tabindex="0" data-ask-view-text>{{ item.text }}</pre>
        <img v-else-if="item.kind === 'image' && item.url" :key="ticket" :data-ticket="ticket" class="ask-viewer-image" :src="item.url" alt="" data-ask-view-image
          @load="imageEvent($event, 'ready')" @error="imageEvent($event, 'failed')" />
      </template>
    </div>
  </section>
</template>

<style scoped>
.ask-viewer {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  background: var(--soda-bg, #1e1f29);
  border: 1px solid var(--soda-menu-border, #44475a);
}
.ask-viewer-label {
  flex: none;
  margin: 0;
  padding: 0.3em 0.8em;
  font-size: 0.8em;
  font-weight: bold;
  background: var(--soda-menu-border, #44475a);
  color: var(--soda-fg, #f8f8f2);
}
.ask-viewer-tabs {
  flex: none;
  display: flex;
  gap: 2px;
  overflow-x: auto;
  padding: 4px 6px 0;
  border-bottom: 1px solid var(--soda-menu-border, #44475a);
}
.ask-viewer-tab {
  font: inherit;
  font-size: 0.85em;
  padding: 0.25em 0.8em;
  border: 1px solid var(--soda-menu-border, #44475a);
  border-bottom: none;
  border-radius: var(--soda-shape-radius) var(--soda-shape-radius) 0 0;
  background: transparent;
  color: var(--soda-fg, #f8f8f2);
  cursor: pointer;
  white-space: nowrap;
}
.ask-viewer-tab[aria-selected="true"] {
  background: var(--soda-accent, #6070a1);
  color: var(--soda-accent-fg, #f8f8f2);
}
.ask-viewer-stage {
  flex: 1 1 auto;
  min-height: 0;
  overflow: auto;
  display: flex;
}
.ask-viewer-stage :deep(.ask-viewer-frame) {
  flex: 1 1 auto;
  width: 100%;
  min-height: 0;
  border: 0;
  background: #fff;
}
.ask-viewer-text {
  margin: 0;
  padding: 0.8em 1em;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  font:
    13px/1.6 ui-monospace,
    "Cascadia Mono",
    Consolas,
    Menlo,
    monospace;
  flex: 1 1 auto;
}
.ask-viewer-image {
  max-width: 100%;
  max-height: 100%;
  margin: auto;
  object-fit: contain;
}
</style>
