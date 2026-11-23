<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, shallowRef } from 'vue';
import { graphReasonLabels, graphRunLabels, type GraphRun } from '../graph-history';
import type { UUID } from '../protocol';

const props = defineProps<{
  link: UUID;
  label: string;
  request: (link: UUID, current: () => boolean) => Promise<GraphRun[]>;
}>();
const emit = defineEmits<{ close: [] }>();
const heading = ref<HTMLElement>();
const runs = shallowRef<GraphRun[]>([]);
const loading = ref(true);
const problem = ref(false);
const formatTime = new Intl.DateTimeFormat('ja-JP', { dateStyle: 'medium', timeStyle: 'medium' });
let live = true;

async function load(): Promise<void> {
  const link = props.link;
  const current = () => live && props.link === link;
  loading.value = true;
  problem.value = false;
  try {
    const latest = await props.request(link, current);
    if (current()) runs.value = latest;
  } catch {
    if (current()) problem.value = true;
  } finally {
    if (current()) loading.value = false;
  }
}

onMounted(() => {
  heading.value?.focus();
  void load();
});
onBeforeUnmount(() => { live = false; });
</script>

<template>
  <section class="link-history" aria-labelledby="link-history-heading">
    <header>
      <h4 id="link-history-heading" ref="heading" tabindex="-1">配送履歴</h4>
      <button type="button" :aria-disabled="loading" @click="!loading && load()">履歴を更新</button>
      <button type="button" class="quiet" @click="emit('close')">履歴を閉じる</button>
    </header>
    <p>{{ label }}</p>
    <p v-if="loading" role="status">配送履歴を読み込み中</p>
    <p v-else-if="problem" role="alert">配送履歴を読み込めませんでした。履歴を更新してください。</p>
    <p v-else-if="!runs.length">配送履歴はありません。</p>
    <ol v-else>
      <li v-for="(run, index) in runs" :key="`${run.atMs}:${index}`">
        <time :datetime="new Date(run.atMs).toISOString()">{{ formatTime.format(run.atMs) }}</time>
        <strong>{{ graphRunLabels[run.result] }}</strong>
        <span v-if="run.result === 'skipped' || run.result === 'failed'">{{ graphReasonLabels[run.reason] }}</span>
        <pre v-if="run.result === 'sent'">{{ run.preview }}</pre>
      </li>
    </ol>
  </section>
</template>

<style scoped>
.link-history { margin-top: .75rem; border-top: 1px solid currentColor; padding-top: .75rem; }
header { display: flex; flex-wrap: wrap; align-items: center; gap: .5rem; }
h4 { flex: 1; margin: 0; }
ol { padding-inline-start: 1.5rem; }
li { margin-block: .5rem; }
li strong, li span { margin-inline-start: .5rem; }
pre { margin-block: .25rem; white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
