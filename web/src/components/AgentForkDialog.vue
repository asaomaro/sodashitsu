<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref } from 'vue';
import type { ForkPane } from '../agent-fork';
import type { ForkNoticeView } from '../fork-messages';

defineProps<{
  source: string;
  session?: string;
  stage: string;
  message: string;
  error: boolean;
  child?: ForkPane;
  canOpenChild: boolean;
  canStart: boolean;
  canChooseWorktree: boolean;
  mode: 'same' | 'worktree';
  branch: string;
  firstNotice: boolean;
  notice?: { status: ForkNoticeView['status']; message: string };
  locked: boolean;
  plannedPath?: string;
  dirtyCount?: number | null;
  path?: { value: string; kind: 'planned' | 'created' };
}>();
const emit = defineEmits<{ close: []; start: []; child: []; mode: ['same' | 'worktree']; branch: [string]; firstNotice: [boolean] }>();
const dialog = ref<HTMLDialogElement>(), title = ref<HTMLElement>();

function keyboard(event: KeyboardEvent): void {
  if (event.isComposing || event.keyCode === 229) {
    if (event.key === 'Escape') event.preventDefault();
    return;
  }
  if (event.key !== 'Tab') return;
  const stops = Array.from(dialog.value?.querySelectorAll<HTMLElement>(
    'button:not(:disabled), input:not([type=radio]):not(:disabled), input[type=radio]:checked:not(:disabled)',
  ) ?? []);
  const active = stops.indexOf(document.activeElement as HTMLElement);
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
    <p v-if="mode === 'same'">元のペイン {{ source }} と同じ作業ディレクトリで分岐します。</p>
    <fieldset v-if="canChooseWorktree" class="fork-target" :disabled="locked">
      <legend>分岐先</legend>
      <label><input type="radio" name="fork-target" value="same" :checked="mode === 'same'" @change="emit('mode', 'same')" />同じ場所</label>
      <label><input type="radio" name="fork-target" value="worktree" :checked="mode === 'worktree'" @change="emit('mode', 'worktree')" />新しいworktree</label>
      <label v-if="mode === 'worktree'" class="fork-branch">新しいブランチ名
        <input type="text" :value="branch" maxlength="128" autocomplete="off" spellcheck="false"
          :aria-invalid="error && stage === 'worktree_unavailable'" aria-describedby="fork-status"
          @input="emit('branch', ($event.currentTarget as HTMLInputElement).value)" />
      </label>
      <label v-if="mode === 'worktree'" class="fork-note-choice">
        <input type="checkbox" :checked="firstNotice" @change="emit('firstNotice', ($event.currentTarget as HTMLInputElement).checked)" />
        最初の知らせを送る（元のフォルダのファイルを変更しないよう伝えます）
      </label>
    </fieldset>
    <p v-if="session">現在の会話 <code>{{ session }}</code></p>
    <p id="fork-status" :role="error ? 'alert' : 'status'" :data-fork-stage="stage">{{ message }}</p>
    <p v-if="plannedPath && !path">予定パス <code dir="ltr">{{ plannedPath }}</code></p>
    <p v-if="dirtyCount === null">未コミット変更の件数を取得できませんでした。</p>
    <p v-else-if="dirtyCount !== undefined && dirtyCount > 0">元の未コミット変更 {{ dirtyCount }} 件は元の場所に残ります。</p>
    <p v-else-if="dirtyCount === 0">未コミット変更はありません。</p>
    <p v-if="path" :data-fork-path="path.kind">{{ path.kind === 'created' ? '作成先' : '予定パス' }} <code dir="ltr">{{ path.value }}</code></p>
    <p v-if="child">分岐先のペイン <code>{{ child.pane_id }}</code></p>
    <p v-if="notice" :data-fork-notice="notice.status" role="status">{{ notice.message }}</p>
    <div class="fork-actions">
      <button v-if="!child" type="button" data-fork-confirm :disabled="!canStart" @click="emit('start')">分岐する</button>
      <button v-if="child" type="button" data-fork-child :disabled="!canOpenChild" @click="emit('child')">分岐先の端末を開く</button>
    </div>
  </dialog>
</template>

<style scoped>
.fork-dialog { width:min(560px,calc(100vw - 24px)); max-height:calc(100dvh - 24px); overflow:auto; overflow-wrap:anywhere; }
.fork-target { display:flex; flex-wrap:wrap; gap:.5rem 1rem; margin:1rem 0; }
.fork-branch { display:grid; flex-basis:100%; gap:.375rem; }
.fork-note-choice { flex-basis:100%; }
.fork-actions { display:flex; justify-content:flex-end; margin-top:1rem; }
</style>
