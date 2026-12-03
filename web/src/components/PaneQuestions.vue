<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, shallowRef, watch } from 'vue';
import {
  choiceGroups, initialQuestionAnswers, visibleQuestions, type ChoiceQuestion, type PendingQuestion, type Question,
  type QuestionAnswer, type QuestionAnswers, type QuestionAsset, type QuestionChoiceMedia,
  type QuestionOrigin, type TableAnswer, type QuestionSubmission,
} from '../pane-questions';
import PaneQuestionChoices from './PaneQuestionChoices.vue';
import PaneQuestionArtifacts from './PaneQuestionArtifacts.vue';
import type { QuestionView } from '../question-screen';
import type { UUID } from '../protocol';

const props = defineProps<{
  view: QuestionView;
  open: boolean;
  loadMedia: (item: PendingQuestion, id: number, signal: AbortSignal) => Promise<Blob>;
}>();
const emit = defineEmits<{
  select: [id: UUID];
  respond: [answers?: QuestionSubmission];
  close: [];
  focusFallback: [];
}>();

const dialog = ref<HTMLDialogElement>();
const heading = ref<HTMLElement>();
const composing = ref(false);
const draft = shallowRef<QuestionAnswers>(Object.create(null));
const otherSelected = shallowRef<Record<string, boolean>>(Object.create(null));
const otherDraft = shallowRef<Record<string, string>>(Object.create(null));
const comments = shallowRef<Record<string, string>>(Object.create(null));
const note = ref('');
const activeOther = computed(() => {
  const result: Record<string, string> = Object.create(null);
  for (const id of Object.keys(otherSelected.value)) if (otherSelected.value[id]) result[id] = otherDraft.value[id] ?? '';
  return result;
});
const record = computed(() => props.view.form);
const fields = computed(() => record.value ? visibleQuestions(record.value.form, draft.value, activeOther.value) : []);
const sources = computed(() => {
  const fields = new Map<string, Map<string, QuestionChoiceMedia>>();
  for (const choice of record.value?.presentation?.choices ?? []) {
    let options = fields.get(choice.question);
    if (!options) {
      options = new Map();
      fields.set(choice.question, options);
    }
    options.set(choice.choice, choice);
  }
  return fields;
});
const mediaAssets = shallowRef<ReadonlyMap<number, QuestionAsset | null>>(new Map());
const mediaUrls = computed(() => {
  const urls = new Map<number, string | null>();
  for (const [id, asset] of mediaAssets.value) urls.set(id, asset?.url ?? null);
  return urls;
});
const withArtifacts = computed(() => !!record.value?.presentation?.views.length);
interface MediaLoad {
  item: PendingQuestion;
  controller: AbortController;
  requested: Set<number>;
  pending: number[];
  reading: boolean;
}
let mediaLoad: MediaLoad | undefined;
const dragging = shallowRef<{ field: string; item: string }>();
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

function setOther(field: ChoiceQuestion, selected: boolean): void {
  otherSelected.value = Object.assign(Object.create(null), otherSelected.value, { [field.id]: selected });
  if (selected && field.type === 'single') update(field.id, undefined);
}

function pick(field: ChoiceQuestion, answer: QuestionAnswer | undefined): void {
  if (field.type === 'single') setOther(field, false);
  update(field.id, answer);
}

function updateOther(id: string, value: string): void {
  otherDraft.value = Object.assign(Object.create(null), otherDraft.value, { [id]: value });
}

function updateComment(id: string, value: string): void {
  comments.value = Object.assign(Object.create(null), comments.value, { [id]: value });
}

function hasChoicePresentation(field: ChoiceQuestion): boolean {
  return sources.value.has(field.id) || field.options.some(option => option.code !== undefined || option.group !== undefined);
}

function clearMedia(): void {
  mediaLoad?.controller.abort();
  mediaLoad = undefined;
  for (const asset of mediaAssets.value.values()) if (asset?.url) URL.revokeObjectURL(asset.url);
  mediaAssets.value = new Map();
}

function requestMedia(item: PendingQuestion, id: number): void {
  if (record.value !== item || !props.open) return;
  if (mediaLoad?.item !== item) {
    clearMedia();
    mediaLoad = { item, controller: new AbortController(), requested: new Set(), pending: [], reading: false };
  }
  const owner = mediaLoad;
  if (owner.requested.has(id)) return;
  owner.requested.add(id);
  owner.pending.push(id);
  if (!owner.reading) void drainMedia(owner);
}

async function drainMedia(owner: MediaLoad): Promise<void> {
  owner.reading = true;
  try {
    while (owner === mediaLoad && owner.pending.length) {
      const id = owner.pending.shift()!;
      let blob: Blob | undefined;
      try {
        blob = await props.loadMedia(owner.item, id, owner.controller.signal);
      } catch {
        if (owner.controller.signal.aborted) return;
      }
      if (owner !== mediaLoad || record.value !== owner.item || !props.open) return;
      const kind = owner.item.presentation?.media[id]?.kind;
      const updated = new Map(mediaAssets.value);
      updated.set(id, blob ? {
        blob,
        ...((kind === 'image' || kind === 'audio') ? { url: URL.createObjectURL(blob) } : {}),
      } : null);
      mediaAssets.value = updated;
    }
  } finally {
    owner.reading = false;
  }
}

type RankQuestion = Extract<Question, { type: 'rank' }>;

function ranked(field: RankQuestion): RankQuestion['options'] {
  const answer = draft.value[field.id];
  if (!Array.isArray(answer)) return field.options;
  const lookup = new Map(field.options.map(option => [option.value, option]));
  return answer.map(id => lookup.get(id)!);
}

function moveRank(field: RankQuestion, item: string, to: number, control?: HTMLButtonElement): void {
  if (props.view.busy || composing.value) return;
  const order = ranked(field).map(option => option.value);
  const from = order.indexOf(item);
  if (from < 0 || from === to || to < 0 || to >= order.length) return;
  order.splice(from, 1);
  order.splice(to, 0, item);
  const current = record.value;
  const restoreFocus = control && document.activeElement === control;
  update(field.id, order);
  if (restoreFocus) {
    void nextTick(() => {
      const active = document.activeElement;
      if (props.open && !props.view.busy && record.value === current && control.isConnected &&
          (active === document.body || active === dialog.value)) {
        control.focus({ preventScroll: true });
      }
    });
  }
}

function startRankDrag(event: DragEvent, field: string, item: string): void {
  if (props.view.busy || composing.value || !event.dataTransfer) {
    event.preventDefault();
    return;
  }
  event.dataTransfer.effectAllowed = 'move';
  event.dataTransfer.setData('text/plain', item);
  dragging.value = { field, item };
}

function allowRankDrop(event: DragEvent, field: string): void {
  if (dragging.value?.field !== field || props.view.busy || composing.value) return;
  event.preventDefault();
  if (event.dataTransfer) event.dataTransfer.dropEffect = 'move';
}

function dropRank(event: DragEvent, field: RankQuestion, to: number): void {
  const current = dragging.value;
  dragging.value = undefined;
  if (!current || current.field !== field.id) return;
  event.preventDefault();
  moveRank(field, current.item, to);
}

function tablePicks(id: string): TableAnswer | undefined {
  const answer = draft.value[id];
  return answer && typeof answer === 'object' && !Array.isArray(answer) ? answer : undefined;
}

function tablePick(id: string, row: string): string {
  return tablePicks(id)?.[row] ?? '';
}

function updateTable(id: string, row: string, option: string): void {
  const next: TableAnswer = Object.assign(Object.create(null), tablePicks(id));
  next[row] = option;
  update(id, next);
}

function focusable(element: HTMLElement | null): element is HTMLElement {
  return !!element?.isConnected && !!element.getClientRects().length && !element.matches(':disabled');
}

function dismiss(): void {
  if (!props.view.busy && !composing.value) emit('close');
}

watch(record, value => {
  clearMedia();
  draft.value = initialQuestionAnswers(value?.form);
  otherSelected.value = Object.create(null);
  otherDraft.value = Object.create(null);
  comments.value = Object.create(null);
  note.value = '';
  composing.value = false;
  dragging.value = undefined;
});

watch(fields, visible => {
  const active = document.activeElement?.closest<HTMLElement>('[data-question-field]');
  if (active && dialog.value?.contains(active) && !visible.some(field => field.id === active.dataset.questionField)) {
    composing.value = false;
    heading.value?.focus();
  }
  if (dragging.value && !visible.some(field => field.id === dragging.value?.field)) dragging.value = undefined;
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

onBeforeUnmount(() => {
  clearMedia();
  dialog.value?.close();
});
</script>

<template>
  <p v-if="message && !open" class="notice" role="status">{{ message }}</p>
  <dialog ref="dialog" class="pane-questions" :class="{ 'pane-questions-with-artifacts': withArtifacts }"
    aria-labelledby="pane-questions-title" @cancel.prevent="dismiss">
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
    <p v-if="record?.presentation?.warnings" class="pane-question-description" role="status">
      外部画像を {{ record.presentation.warnings }} 件取得できませんでした。
    </p>
    <div v-if="record" class="pane-question-layout" :class="{ 'pane-question-layout-side': withArtifacts }">
    <div class="pane-question-fields" :aria-busy="view.busy" @compositionstart="composing = true" @compositionend="composing = false">
      <fieldset v-for="(field, index) in fields" :key="field.id" :data-question-field="field.id" :disabled="view.busy">
        <legend>{{ field.label }} <small v-if="field.required">必須</small></legend>
        <p v-if="field.help" :id="`pane-question-help-${index}`" class="pane-question-description">{{ field.help }}</p>
        <textarea
          v-if="field.type === 'text' || field.type === 'edit'"
          :aria-label="field.label"
          :aria-describedby="field.help ? `pane-question-help-${index}` : undefined"
          :aria-required="field.required"
          :class="{
            'pane-question-edit': field.type === 'edit',
            'pane-question-edit-mono': field.type === 'edit' && field.mono !== false,
          }"
          :rows="field.type === 'edit' ? (field.rows ?? 6) : undefined"
          :value="value(field.id)"
          @input="update(field.id, ($event.target as HTMLTextAreaElement).value)"
        />
        <PaneQuestionChoices
          v-else-if="(field.type === 'single' || field.type === 'multi') && hasChoicePresentation(field)"
          :field="field"
          :answer="draft[field.id]"
          :other-selected="!!otherSelected[field.id]"
          :description="field.help ? `pane-question-help-${index}` : undefined"
          :media="sources.get(field.id)"
          :media-urls="mediaUrls"
          @request-media="id => requestMedia(record!, id)"
          @pick="value => pick(field, value)"
          @toggle="(value, selected) => toggle(field.id, value, selected)"
        />
        <select
          v-else-if="field.type === 'single'"
          :aria-label="field.label"
          :aria-describedby="field.help ? `pane-question-help-${index}` : undefined"
          :aria-required="field.required"
          :value="value(field.id)"
          @change="pick(field, ($event.target as HTMLSelectElement).value || undefined)"
        >
          <option value="">{{ field.required ? '選択してください' : '回答を省略' }}</option>
          <option v-for="choice in field.options" :key="choice.value" :value="choice.value">{{ choice.label }}</option>
        </select>
        <ol
          v-else-if="field.type === 'rank'"
          class="pane-question-rank"
          :aria-label="field.label"
          :aria-describedby="field.help ? `pane-question-help-${index}` : undefined"
        >
          <li
            v-for="(choice, position) in ranked(field)"
            :key="choice.value"
            :draggable="!view.busy && !composing"
            @dragstart="startRankDrag($event, field.id, choice.value)"
            @dragover="allowRankDrop($event, field.id)"
            @drop="dropRank($event, field, position)"
            @dragend="dragging = undefined"
          >
            <div class="pane-question-rank-item">
              <span>{{ choice.label }}</span>
              <div class="pane-question-rank-controls">
                <button
                  type="button"
                  class="quiet"
                  :aria-label="`${choice.label} を上へ`"
                  :aria-disabled="position === 0"
                  @click="moveRank(field, choice.value, position - 1, $event.currentTarget as HTMLButtonElement)"
                >↑</button>
                <button
                  type="button"
                  class="quiet"
                  :aria-label="`${choice.label} を下へ`"
                  :aria-disabled="position === field.options.length - 1"
                  @click="moveRank(field, choice.value, position + 1, $event.currentTarget as HTMLButtonElement)"
                >↓</button>
              </div>
            </div>
          </li>
        </ol>
        <div v-else-if="field.type === 'table'" class="pane-question-table-scroll">
          <table :aria-label="field.label" :aria-describedby="field.help ? `pane-question-help-${index}` : undefined">
            <thead>
              <tr>
                <th scope="col">{{ field.row_label ?? '項目' }}</th>
                <th scope="col">{{ field.pick_label ?? '選択' }}</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="row in field.rows" :key="row.value">
                <th scope="row">{{ row.label }}</th>
                <td>
                  <div v-if="field.options.length <= 5" class="pane-question-table-options">
                    <label v-for="choice in field.options" :key="choice.value" class="pane-question-choice">
                      <input
                        type="radio"
                        :name="`question-${index}-${row.value}`"
                        :aria-label="`${row.label} – ${choice.label}`"
                        :checked="tablePick(field.id, row.value) === choice.value"
                        @change="updateTable(field.id, row.value, choice.value)"
                      >
                      <span>{{ choice.label }}<small v-if="choice.group"> · {{ choice.group }}</small></span>
                    </label>
                  </div>
                  <select
                    v-else
                    :aria-label="row.label"
                    :value="tablePick(field.id, row.value)"
                    @change="updateTable(field.id, row.value, ($event.target as HTMLSelectElement).value)"
                  >
                    <template v-for="(block, blockIndex) in choiceGroups(field.options)" :key="blockIndex">
                      <optgroup v-if="block.group" :label="block.group">
                        <option v-for="choice in block.options" :key="choice.value" :value="choice.value">{{ choice.label }}</option>
                      </optgroup>
                      <template v-else>
                        <option v-for="choice in block.options" :key="choice.value" :value="choice.value">{{ choice.label }}</option>
                      </template>
                    </template>
                  </select>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
        <label v-for="choice in field.type === 'multi' && !hasChoicePresentation(field) ? field.options : []" :key="choice.value" class="pane-question-choice">
          <input
            type="checkbox"
            :checked="checked(field.id, choice.value)"
            :aria-describedby="field.help ? `pane-question-help-${index}` : undefined"
            @change="toggle(field.id, choice.value, ($event.target as HTMLInputElement).checked)"
          >
          <span>{{ choice.label }}</span>
        </label>
        <template v-if="(field.type === 'single' || field.type === 'multi') && field.allow_other">
          <label class="pane-question-choice">
            <input type="checkbox"
              :checked="!!otherSelected[field.id]" @change="setOther(field, ($event.target as HTMLInputElement).checked)">
            <span>その他</span>
          </label>
          <textarea v-if="otherSelected[field.id]" :aria-label="`${field.label} その他`" :value="otherDraft[field.id] ?? ''"
            @input="updateOther(field.id, ($event.target as HTMLTextAreaElement).value)" />
        </template>
        <label v-if="field.type !== 'text' && (field.comment ?? record.form.comments ?? false)">
          {{ field.label }} コメント
          <textarea :aria-label="`${field.label} コメント`" :value="comments[field.id] ?? ''"
            @input="updateComment(field.id, ($event.target as HTMLTextAreaElement).value)" />
        </label>
      </fieldset>
      <label v-if="record.form.note">備考<textarea aria-label="備考" v-model="note" :disabled="view.busy" /></label>
    </div>
    <PaneQuestionArtifacts v-if="record.presentation?.views.length" :key="record.question.id"
      :presentation="record.presentation" :origin="source(record.question.origin)" :assets="mediaAssets"
      @load="id => requestMedia(record!, id)" @focus-question="heading?.focus()"
    />
    </div>
    <div class="dialog-actions">
      <button type="button" class="quiet" :disabled="view.busy" @click="dismiss">閉じる</button>
      <button type="button" class="danger quiet" :disabled="!record || view.busy || composing" @click="emit('respond')">質問を取り消す</button>
      <button type="button" :disabled="!record || view.busy || composing" @click="emit('respond', { answers: draft, other: activeOther, comments, note: record?.form.note ? note : undefined })">回答を送る</button>
    </div>
  </dialog>
</template>

<style scoped>
.pane-questions {
  width: min(42rem, calc(100% - 2rem));
  max-height: calc(100dvh - 2rem);
  overflow: auto;
}
.pane-questions-with-artifacts { width: min(75rem, calc(100% - 2rem)); }
.pane-question-layout-side {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1.15fr);
  align-items: start;
  gap: 1rem;
}
.pane-question-fields { min-width: 0; }
@media (max-width: 767px) {
  .pane-question-layout-side { grid-template-columns: minmax(0, 1fr); }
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
  width: 100%;
  resize: vertical;
}
.pane-question-fields textarea:not(.pane-question-edit) {
  min-height: 5rem;
}
.pane-question-fields .pane-question-edit {
  font-family: inherit;
}
.pane-question-fields .pane-question-edit-mono {
  font-family: ui-monospace, monospace;
}
.pane-question-choice {
  display: flex;
  align-items: baseline;
  gap: .5rem;
}
.pane-question-choice input {
  width: auto;
}
.pane-question-rank {
  padding-inline-start: 1.6rem;
}
.pane-question-rank-item,
.pane-question-rank-controls,
.pane-question-table-options {
  display: flex;
  align-items: center;
  gap: .5rem;
}
.pane-question-rank-item {
  justify-content: space-between;
  overflow-wrap: anywhere;
}
.pane-question-rank li[draggable='true'] {
  cursor: grab;
}
.pane-question-rank-controls button[aria-disabled='true'] {
  opacity: .5;
}
.pane-question-table-scroll {
  overflow-x: auto;
}
.pane-question-table-scroll table {
  width: 100%;
  border-collapse: collapse;
}
.pane-question-table-scroll :is(th, td) {
  padding: .4rem .5rem;
  text-align: start;
  overflow-wrap: anywhere;
}
.pane-question-table-options {
  flex-wrap: wrap;
}
</style>
