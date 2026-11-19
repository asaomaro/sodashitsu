<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, shallowRef, watch } from 'vue';
import { initialQuestionAnswers, type QuestionAnswer, type QuestionAnswers, type QuestionOrigin } from '../pane-questions';
import type { QuestionView } from '../question-screen';
import type { UUID } from '../protocol';

const props = defineProps<{ view: QuestionView; open: boolean }>();
const emit = defineEmits<{
  select: [id: UUID];
  respond: [answers?: QuestionAnswers];
  close: [];
  focusFallback: [];
}>();

const dialog = ref<HTMLDialogElement>();
const heading = ref<HTMLElement>();
const composing = ref(false);
const draft = shallowRef<QuestionAnswers>(Object.create(null));
const record = computed(() => props.view.form);
let opener: HTMLElement | null = null;

const feedback: Record<string, string> = {
  question_closed: 'この質問は終了しました。別の画面での回答や時間切れが考えられます。',
  question_answered: '回答を送りました。',
  question_cancelled: 'ペインの質問を取り消しました。',
  invalid_request: '必須の回答、選択肢、入力の長さを確認してください。',
  authentication_required: '質問を利用するにはログインが必要です。',
  outcome_unknown: '質問の結果を確認できませんでした。',
  capacity: '質問の処理が混み合っています。',
  unavailable: '質問を利用できませんでした。',
};
const message = computed(() => props.view.feedback === null ? '' :
  (feedback[props.view.feedback] ?? '質問を更新できませんでした。'));

function source(origin: QuestionOrigin): string {
  const entry = (label: string | null, id: UUID) => label ? `${label} (${id.slice(0, 8)})` : id.slice(0, 8);
  return [
    entry(origin.workspace_label, origin.workspace_id),
    entry(origin.tab_label, origin.tab_id),
    entry(origin.pane_label, origin.pane_id),
  ].join(' / ');
}

function value(id: string): string {
  const answer = draft.value[id];
  return typeof answer === 'string' ? answer : '';
}

function update(id: string, answer: QuestionAnswer | undefined): void {
  const next: QuestionAnswers = Object.assign(Object.create(null), draft.value);
  if (answer === undefined) delete next[id];
  else next[id] = answer;
  draft.value = next;
}

function checked(id: string, option: string): boolean {
  const answer = draft.value[id];
  return Array.isArray(answer) && answer.includes(option);
}

function toggle(id: string, option: string, selected: boolean): void {
  const answer = draft.value[id];
  const choices = Array.isArray(answer) ? answer : [];
  const next = selected ? [...choices, option] : choices.filter(value => value !== option);
  update(id, next.length ? next : undefined);
}

function focusable(element: HTMLElement | null): element is HTMLElement {
  return !!element?.isConnected && !!element.getClientRects().length && !element.matches(':disabled');
}

function dismiss(): void {
  if (!props.view.busy && !composing.value) emit('close');
}

watch(record, value => {
  draft.value = initialQuestionAnswers(value?.form);
  composing.value = false;
});

watch(() => props.open, async (open) => {
  await nextTick();
  const element = dialog.value;
  if (!element || props.open !== open) return;
  if (open && !element.open) {
    opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    element.showModal();
    heading.value?.focus();
  } else if (!open && element.open) {
    const active = document.activeElement;
    const restore = !active || active === document.body || element.contains(active);
    element.close();
    if (restore) {
      if (focusable(opener)) opener.focus();
      else emit('focusFallback');
    }
    opener = null;
  }
}, { flush: 'post' });

onBeforeUnmount(() => dialog.value?.close());
</script>

<template>
  <p v-if="message && !open" class="notice" role="status">{{ message }}</p>
  <dialog ref="dialog" class="pane-questions" aria-labelledby="pane-questions-title" @cancel.prevent="dismiss">
    <h2 id="pane-questions-title" ref="heading" tabindex="-1">ペインからの質問</h2>
    <label v-if="view.rows.length > 1" for="pane-question-select">質問の発信元</label>
    <select
      v-if="view.rows.length > 1"
      id="pane-question-select"
      :value="view.selected"
      :disabled="view.busy || composing"
      @change="emit('select', ($event.target as HTMLSelectElement).value)"
    >
      <option v-for="row in view.rows" :key="row.id" :value="row.id">{{ source(row.origin) }}</option>
    </select>
    <template v-if="record">
      <p class="pane-question-origin" data-question-origin>
        {{ source(record.question.origin) }} · 実行 {{ record.question.origin.run_id.slice(0, 8) }}
      </p>
      <h3>{{ record.form.title }}</h3>
      <p v-if="record.form.intro" class="pane-question-description">{{ record.form.intro }}</p>
    </template>
    <p v-else-if="view.selected" role="status">質問を読み込んでいます。</p>
    <p v-if="message && open" class="error" role="alert">{{ message }}</p>
    <div v-if="record" class="pane-question-fields" :aria-busy="view.busy" @compositionstart="composing = true" @compositionend="composing = false">
      <fieldset v-for="(field, index) in record.form.questions" :key="field.id" :disabled="view.busy">
        <legend>{{ field.label }} <small v-if="field.required">必須</small></legend>
        <p v-if="field.help" :id="`pane-question-help-${index}`" class="pane-question-description">{{ field.help }}</p>
        <textarea
          v-if="field.type === 'text'"
          :aria-label="field.label"
          :aria-describedby="field.help ? `pane-question-help-${index}` : undefined"
          :aria-required="field.required"
          :value="value(field.id)"
          @input="update(field.id, ($event.target as HTMLTextAreaElement).value)"
        />
        <select
          v-else-if="field.type === 'single'"
          :aria-label="field.label"
          :aria-describedby="field.help ? `pane-question-help-${index}` : undefined"
          :aria-required="field.required"
          :value="value(field.id)"
          @change="update(field.id, ($event.target as HTMLSelectElement).value || undefined)"
        >
          <option value="">{{ field.required ? '選択してください' : '回答を省略' }}</option>
          <option v-for="choice in field.options" :key="choice.value" :value="choice.value">{{ choice.label }}</option>
        </select>
        <label v-for="choice in field.type === 'multi' ? field.options : []" :key="choice.value" class="pane-question-choice">
          <input
            type="checkbox"
            :checked="checked(field.id, choice.value)"
            :aria-describedby="field.help ? `pane-question-help-${index}` : undefined"
            @change="toggle(field.id, choice.value, ($event.target as HTMLInputElement).checked)"
          >
          <span>{{ choice.label }}</span>
        </label>
      </fieldset>
    </div>
    <div class="dialog-actions">
      <button type="button" class="quiet" :disabled="view.busy" @click="dismiss">閉じる</button>
      <button type="button" class="danger quiet" :disabled="!record || view.busy || composing" @click="emit('respond')">質問を取り消す</button>
      <button type="button" :disabled="!record || view.busy || composing" @click="emit('respond', draft)">回答を送る</button>
    </div>
  </dialog>
</template>

<style scoped>
.pane-questions {
  width: min(42rem, calc(100% - 2rem));
  max-height: calc(100dvh - 2rem);
  overflow: auto;
}
.pane-question-origin,
.pane-question-description {
  overflow-wrap: anywhere;
  white-space: pre-wrap;
}
.pane-question-fields fieldset {
  margin: 0 0 1rem;
  min-width: 0;
}
.pane-question-fields textarea {
  box-sizing: border-box;
  display: block;
  min-height: 5rem;
  width: 100%;
  resize: vertical;
}
.pane-question-choice {
  display: flex;
  align-items: baseline;
  gap: .5rem;
}
.pane-question-choice input {
  width: auto;
}
</style>
