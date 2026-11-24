<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref } from 'vue';
import type { ForkPane } from '../agent-fork';

defineProps<{
  source: string;
  session?: string;
  stage: string;
  message: string;
  error: boolean;
  child?: ForkPane;
  canOpenChild: boolean;
  canStart: boolean;
}>();
const emit = defineEmits<{ close: []; start: []; child: [] }>();
const dialog = ref<HTMLDialogElement>(), title = ref<HTMLElement>();

function keyboard(event: KeyboardEvent): void {
  if (event.isComposing || event.keyCode === 229) {
    if (event.key === 'Escape') event.preventDefault();
    return;
  }
  if (event.key !== 'Tab') return;
  const stops = Array.from(dialog.value?.querySelectorAll('button:not(:disabled)') ?? []) as HTMLButtonElement[];
  const active = stops.indexOf(document.activeElement as HTMLButtonElement);
  if (event.shiftKey && active <= 0 || !event.shiftKey && (active < 0 || active === stops.length - 1)) {
    event.preventDefault();
    (event.shiftKey ? stops.at(-1) : stops[0])?.focus();
  }
}

function ownsFocus(): boolean { return !!dialog.value?.contains(document.activeElement); }
defineExpose({ ownsFocus });
onMounted(async () => {
  await nextTick();
  dialog.value?.showModal();
  title.value?.focus();
});
onBeforeUnmount(() => dialog.value?.close());
</script>

<template>
  <dialog ref="dialog" class="extension-manager fork-dialog" aria-labelledby="fork-dialog-title"
    @cancel.prevent="emit('close')" @keydown="keyboard" @keydown.stop @keyup.stop @paste.stop @wheel.stop>
    <div class="extension-header">
      <h2 id="fork-dialog-title" ref="title" tabindex="-1">会話を分岐</h2>
      <button type="button" @click="emit('close')">閉じる</button>
    </div>
    <p>元のペイン {{ source }} と同じ作業ディレクトリで分岐します。</p>
    <p v-if="session">現在の会話 <code>{{ session }}</code></p>
    <p :role="error ? 'alert' : 'status'" :data-fork-stage="stage">{{ message }}</p>
    <p v-if="child">分岐先のペイン <code>{{ child.pane_id }}</code></p>
    <div class="fork-actions">
      <button v-if="!child" type="button" data-fork-confirm :disabled="!canStart" @click="emit('start')">分岐する</button>
      <button v-if="child" type="button" data-fork-child :disabled="!canOpenChild" @click="emit('child')">分岐先の端末を開く</button>
    </div>
  </dialog>
</template>

<style scoped>
.fork-dialog { width:min(560px,calc(100vw - 24px)); max-height:calc(100dvh - 24px); overflow:auto; overflow-wrap:anywhere; }
.fork-actions { display:flex; justify-content:flex-end; margin-top:1rem; }
</style>
