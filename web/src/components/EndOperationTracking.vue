<script setup lang="ts">
import { nextTick, ref } from 'vue';

const props = defineProps<{ disabled: boolean; forget: () => void }>();
const confirming = ref(false);
const problem = ref('');
const opener = ref<HTMLButtonElement>();
const back = ref<HTMLButtonElement>();

async function ask(): Promise<void> {
  if (props.disabled) return;
  problem.value = '';
  confirming.value = true;
  await nextTick();
  if (confirming.value) back.value?.focus();
}

async function cancel(): Promise<void> {
  confirming.value = false;
  await nextTick();
  if (!confirming.value) opener.value?.focus();
}

async function accept(event: MouseEvent): Promise<void> {
  if (props.disabled || !confirming.value) return;
  const area = (event.currentTarget as HTMLElement).closest('dialog, [data-pane-id]');
  try { props.forget(); }
  catch {
    problem.value = 'この操作の追跡を終了できませんでした。';
    return;
  }
  await nextTick();
  if (document.activeElement !== document.body || !area?.isConnected) return;
  area.querySelector<HTMLElement>('h2[tabindex], button:not(:disabled)')?.focus();
}
</script>

<template>
  <button v-if="!confirming" ref="opener" type="button" class="quiet" :disabled="disabled" @click="ask">結果の追跡を終了</button>
  <div v-else @keydown.esc.stop.prevent="cancel">
    <p>この画面の操作IDと結果を削除します。</p>
    <button ref="back" type="button" class="quiet" @click="cancel">追跡を続ける</button>
    <button type="button" :disabled="disabled" @click="accept">追跡の終了を確定</button>
    <p v-if="problem" role="alert">{{ problem }}</p>
  </div>
</template>
