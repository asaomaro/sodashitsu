<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, useId, watch } from 'vue';
import { QuestionArtifactFrame } from '../question-artifact-frame';
import type { QuestionAsset, QuestionPresentation } from '../pane-questions';

const props = defineProps<{
  presentation: QuestionPresentation;
  origin: string;
  assets: ReadonlyMap<number, QuestionAsset | null>;
}>();
const emit = defineEmits<{ load: [id: number]; focusQuestion: [] }>();
const id = useId();
const active = ref<number | null>(0);
const focus = ref(0);
const tabs = ref<HTMLElement>();
const frameHost = ref<HTMLElement>();
const content = ref<string>();
const problem = ref('');
const item = computed(() => active.value === null ? undefined : props.presentation.views[active.value]);
const medium = computed(() => item.value ? props.presentation.media[item.value.media] : undefined);
const asset = computed(() => medium.value ? props.assets.get(medium.value.id) : undefined);
let frame: QuestionArtifactFrame | undefined;

function setFrameHost(element: unknown): void {
  frameHost.value = element instanceof HTMLElement ? element : undefined;
}

watch(medium, current => { if (current) emit('load', current.id); }, { immediate: true });
watch([item, asset], async ([current, loaded], _, cleanup) => {
  frame?.close();
  frame = undefined;
  content.value = undefined;
  problem.value = '';
  const selected = medium.value;
  if (!current || !loaded || !selected || selected.kind === 'image') return;
  let live = true;
  cleanup(() => { live = false; frame?.close(); frame = undefined; });
  try {
    const text = await loaded.blob.text();
    if (!live) return;
    if (selected.kind === 'text') {
      content.value = text;
    } else if (selected.kind === 'markdown' || selected.kind === 'html') {
      await nextTick();
      if (!live || !frameHost.value) return;
      frame = new QuestionArtifactFrame(frameHost.value, selected.kind, text, {
        action: action => { if (action === 'escape') closeView(); else emit('focusQuestion'); },
        failure: (reason, wasFocused) => {
          problem.value = reason === 'navigated' ? '成果物の画面が移動しました。' : '成果物を表示できません。';
          if (wasFocused && active.value !== null) focusTab(active.value);
        },
      });
    }
  } catch {
    if (live) problem.value = '成果物を表示できません。';
  }
}, { immediate: true, flush: 'post' });

function focusTab(index: number): void {
  focus.value = index;
  void nextTick(() => tabs.value?.querySelectorAll<HTMLElement>('[role=tab]')[index]?.focus());
}

function closeView(): void {
  if (active.value === null) return;
  const index = active.value;
  active.value = null;
  focusTab(index);
}

function onTabKey(event: KeyboardEvent): void {
  const size = props.presentation.views.length;
  let target: number;
  switch (event.key) {
    case 'ArrowLeft': target = (focus.value + size - 1) % size; break;
    case 'ArrowRight': target = (focus.value + 1) % size; break;
    case 'Home': target = 0; break;
    case 'End': target = size - 1; break;
    default: return;
  }
  event.preventDefault();
  focusTab(target);
}

onBeforeUnmount(() => frame?.close());
</script>

<template>
  <section class="question-artifacts" aria-label="成果物">
    <p class="question-artifacts-origin" data-question-artifact-origin>{{ origin }} の成果物</p>
    <div ref="tabs" role="tablist" class="question-artifact-tabs" aria-label="成果物の一覧" @keydown="onTabKey">
      <button v-for="(entry, index) in presentation.views" :key="index" :id="`${id}-tab-${index}`"
        type="button" role="tab" class="quiet" :aria-controls="`${id}-panel-${index}`"
        :aria-selected="active === index" :tabindex="focus === index ? 0 : -1"
        @focus="focus = index" @click="active = index; focus = index">
        {{ entry.title }}
      </button>
    </div>
    <div v-for="(entry, index) in presentation.views" :key="index" :id="`${id}-panel-${index}`"
      role="tabpanel" :aria-labelledby="`${id}-tab-${index}`" :hidden="active !== index"
      class="question-artifact-panel">
      <template v-if="active === index">
        <button type="button" class="quiet close-artifact" @click="closeView">成果物を閉じる</button>
        <p v-if="problem || asset === null" role="status">{{ problem || '成果物を読み込めません。' }}</p>
        <p v-else-if="asset === undefined" role="status">成果物を読み込んでいます。</p>
        <img v-else-if="medium?.kind === 'image'" :src="asset.url" :alt="entry.title">
        <pre v-else-if="medium?.kind === 'text'" tabindex="0">{{ content }}</pre>
        <div v-else :ref="setFrameHost" class="question-artifact-frame"></div>
      </template>
    </div>
  </section>
</template>

<style scoped>
.question-artifacts {
  border: 1px solid var(--border);
  border-radius: .4rem;
  min-width: 0;
  padding: .6rem;
}
.question-artifacts-origin { margin-block-end: .45rem; overflow-wrap: anywhere; }
.question-artifact-tabs { display: flex; gap: .25rem; overflow-x: auto; padding: .2rem .25rem .35rem; }
.question-artifact-tabs button[aria-selected=true] { border-color: var(--accent); }
.close-artifact { display: block; margin: .45rem 0 .45rem auto; }
.question-artifact-panel img { display: block; max-inline-size: 100%; max-block-size: 55dvh; object-fit: contain; }
.question-artifact-panel pre { max-block-size: 55dvh; overflow: auto; white-space: pre; }
.question-artifact-frame :deep(iframe) {
  display: block;
  inline-size: 100%;
  block-size: clamp(13rem, 48dvh, 40rem);
  border: 0;
  background: #fff;
}
</style>
