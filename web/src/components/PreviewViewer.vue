<script setup lang="ts">
import { onBeforeUnmount, ref } from 'vue';
import { type Client, type PreviewViewerTarget, OperationError } from '../client';
import type { UUID } from '../protocol';

const props = defineProps<{
  client: Client;
  epoch: number;
  target: PreviewViewerTarget;
}>();
const emit = defineEmits<{ close: [] }>();
const viewer = ref<{ id: UUID; helperConnected: boolean } | null>(null);
const busy = ref(false);
const feedback = ref('');
const { client, epoch, target } = props;
let closed = false;
let requested = false;
let timer: ReturnType<typeof setTimeout> | undefined;

function stopRefresh(): void {
  clearTimeout(timer);
  timer = undefined;
}

function failed(error: unknown): string {
  if (error instanceof OperationError) {
    if (error.code === 'preview_not_found') return '表示許可の期限が切れました。';
    if (error.code === 'capacity') return 'この機器の表示許可が上限に達しました。';
  }
  return '表示許可を確認できませんでした。';
}

async function release(): Promise<void> {
  stopRefresh();
  viewer.value = null;
  if (!requested) return;
  requested = false;
  // The control lane places this after a watch even when its ID is still pending.
  await client.unwatchPreviewViewer(epoch, target);
}

async function watchViewer(expected?: UUID): Promise<void> {
  if (closed || busy.value) return;
  busy.value = true;
  feedback.value = '';
  requested = true;
  try {
    const current = await client.watchPreviewViewer(epoch, target, expected, expected ? () => !closed : undefined);
    if (closed) return;
    viewer.value = current;
    timer = setTimeout(() => { void watchViewer(current.id); }, 30_000);
  } catch (error) {
    if (!closed) {
      feedback.value = failed(error);
      await release().catch(() => {});
    }
  } finally {
    if (!closed) busy.value = false;
  }
}

async function revoke(): Promise<void> {
  busy.value = true;
  feedback.value = '';
  try {
    await release();
  } catch (error) {
    if (!closed) feedback.value = failed(error);
  } finally {
    if (!closed) busy.value = false;
  }
}

onBeforeUnmount(() => {
  closed = true;
  void release().catch(() => {});
});
</script>

<template>
  <section class="terminal-toolbar" aria-label="Webプレビューの表示許可">
    <div class="terminal-heading">
      <strong>Webプレビュー</strong>
      <small v-if="viewer" role="status">許可済み <code>{{ viewer.id }}</code> · {{ viewer.helperConnected ? 'ヘルパー接続中' : 'ヘルパー未接続' }}</small>
      <small v-else-if="feedback" role="status">{{ feedback }}</small>
    </div>
    <button v-if="viewer" :disabled="busy" @click="revoke">許可を取り消す</button>
    <button v-else :disabled="busy" @click="watchViewer()">このペインでの表示を許可</button>
    <button class="quiet" @click="emit('close')">閉じる</button>
  </section>
</template>
