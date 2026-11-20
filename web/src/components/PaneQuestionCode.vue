<script setup lang="ts">
import { computed } from 'vue';

const props = defineProps<{ code: string; lang?: string }>();
const MAX_DIFF_RUNS = 256;
const diff = computed(() => {
  const runs: { start: number; end: number; color?: string }[] = [];
  let start = 0;
  if (props.lang === 'diff') {
    while (start < props.code.length) {
      const newline = props.code.indexOf('\n', start);
      const end = newline < 0 ? props.code.length : newline + 1;
      const color = lineClass(props.code, start);
      const last = runs.at(-1);
      if (last && last.color === color) last.end = end;
      else if (runs.length < MAX_DIFF_RUNS) runs.push({ start, end, color });
      else break;
      start = end;
    }
  }
  return {
    runs: runs.map(run => ({ ...run, text: props.code.slice(run.start, run.end) })),
    tail: props.code.slice(start),
  };
});

function lineClass(code: string, offset: number): string | undefined {
  if (code.startsWith('@@', offset)) return 'hunk';
  if (code.startsWith('+', offset)) return 'addition';
  if (code.startsWith('-', offset)) return 'deletion';
}
</script>

<template>
  <pre class="question-code" tabindex="0" aria-label="コードのプレビュー"><code><span
    v-for="run in diff.runs" :key="run.start" :class="run.color"
  >{{ run.text }}</span>{{ diff.tail }}</code></pre>
</template>

<style scoped>
.question-code {
  overflow: auto;
  max-height: 18rem;
  margin: .35rem 0;
  padding: .5rem;
  border: 1px solid currentColor;
  border-radius: .3rem;
  text-align: start;
  white-space: pre;
}
.question-code .hunk { color: #93c5fd; }
.question-code .addition { color: #86efac; }
.question-code .deletion { color: #fda4af; }
</style>
