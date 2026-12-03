<script setup lang="ts">
import { computed, ref, useId, watch } from 'vue';
import { choiceGroups, type ChoiceQuestion, type QuestionAnswer, type QuestionChoiceMedia } from '../pane-questions';
import PaneQuestionCode from './PaneQuestionCode.vue';

const props = defineProps<{
  field: ChoiceQuestion;
  answer?: QuestionAnswer;
  otherSelected?: boolean;
  description?: string;
  media?: ReadonlyMap<string, QuestionChoiceMedia>;
  mediaUrls: ReadonlyMap<number, string | null>;
}>();
const emit = defineEmits<{
  pick: [value: string | undefined];
  toggle: [value: string, checked: boolean];
  requestMedia: [id: number];
}>();
const radioName = useId();
const hovered = ref<string>();
const focused = ref<string>();
const preview = ref<HTMLElement>();
const groups = computed(() => choiceGroups(props.field.options));
const side = computed(() => {
  const code = props.field.options.some(option => option.code !== undefined);
  if (props.field.preview === 'inline') return false;
  if (code) return true;
  return props.field.preview === 'side' && props.field.options.some(option => props.media?.get(option.value)?.image !== undefined);
});
const shown = computed(() => {
  const { options } = props.field;
  return options.find(option => option.value === (hovered.value ?? focused.value)) ??
    options.find(option => selected(option.value)) ?? options[0];
});
const requested = computed(() => {
  const media = props.media;
  if (!media) return [];
  const ids: number[] = [];
  for (const source of media.values()) {
    if (source.image !== undefined && (!side.value || source.choice === shown.value?.value)) ids.push(source.image);
    if (source.audio !== undefined) ids.push(source.audio);
  }
  return ids;
});
watch(requested, ids => { for (const id of ids) emit('requestMedia', id); }, { immediate: true });

function asset(choice: string, kind: 'image' | 'audio'): string | null | undefined {
  const id = props.media?.get(choice)?.[kind];
  return id === undefined ? undefined : props.mediaUrls.get(id);
}

function selected(id: string): boolean {
  const value = props.answer;
  return Array.isArray(value) ? value.includes(id) : value === id;
}

function update(id: string, checked: boolean): void {
  if (props.field.type === 'multi') emit('toggle', id, checked);
  else if (checked) emit('pick', id);
}

function focusChoice(id: string): void {
  hovered.value = undefined;
  focused.value = id;
}

function leaveChoice(event: FocusEvent): void {
  if (!(event.relatedTarget instanceof Node) || !preview.value?.contains(event.relatedTarget)) focused.value = undefined;
}
</script>

<template>
  <div class="question-choices" :class="{ 'question-choices-side': side }">
    <div class="question-choice-options">
      <label v-if="field.type === 'single' && !field.required" class="question-choice">
        <input type="radio" :name="radioName" :checked="answer === undefined && !otherSelected" @change="emit('pick', undefined)">
        回答を省略
      </label>
      <div v-for="(block, index) in groups" :key="index" :role="block.group ? 'group' : undefined" :aria-label="block.group">
        <div v-if="block.group" class="question-choice-group">{{ block.group }}</div>
        <div
          v-for="choice in block.options"
          :key="choice.value"
          class="question-choice-option"
          @mouseenter="hovered = choice.value"
          @mouseleave="hovered = undefined"
          @focusin="focusChoice(choice.value)"
          @focusout="leaveChoice"
        >
          <label class="question-choice">
            <input
              :type="field.type === 'single' ? 'radio' : 'checkbox'"
              :name="field.type === 'single' ? radioName : undefined"
              :checked="selected(choice.value)"
              :aria-describedby="description"
              @change="update(choice.value, ($event.target as HTMLInputElement).checked)"
            >
            <span>{{ choice.label }}</span>
          </label>
          <template v-if="media?.get(choice.value)?.audio !== undefined">
            <audio v-if="asset(choice.value, 'audio')" :src="asset(choice.value, 'audio')!" :aria-label="`${choice.label} の音声`"
              controls preload="none" />
            <small v-else>{{ asset(choice.value, 'audio') === null ? '音声を読み込めません。' : '音声を読み込んでいます。' }}</small>
          </template>
          <template v-if="!side && media?.get(choice.value)?.image !== undefined">
            <img v-if="asset(choice.value, 'image')" :src="asset(choice.value, 'image')!" :alt="choice.label"
              class="question-choice-image" :style="{ height: `${field.thumb ?? 160}px` }">
            <small v-else>{{ asset(choice.value, 'image') === null ? '画像を読み込めません。' : '画像を読み込んでいます。' }}</small>
          </template>
          <PaneQuestionCode v-if="!side && choice.code !== undefined" :code="choice.code" :lang="choice.lang" />
        </div>
      </div>
    </div>
    <aside v-if="side && shown" ref="preview" class="question-choice-preview" aria-label="選択肢のプレビュー" @focusout="leaveChoice">
      <strong>{{ shown.label }}</strong>
      <small v-if="shown.lang">{{ shown.lang }}</small>
      <template v-if="media?.get(shown.value)?.image !== undefined">
        <img v-if="asset(shown.value, 'image')" :src="asset(shown.value, 'image')!" :alt="shown.label"
          class="question-choice-image">
        <p v-else>{{ asset(shown.value, 'image') === null ? '画像を読み込めません。' : '画像を読み込んでいます。' }}</p>
      </template>
      <PaneQuestionCode v-if="shown.code !== undefined" :code="shown.code" :lang="shown.lang" />
    </aside>
  </div>
</template>

<style scoped>
.question-choices-side {
  display: grid;
  grid-template-columns: minmax(8rem, 2fr) minmax(0, 3fr);
  gap: .75rem;
}
.question-choice-options, .question-choice-preview { min-width: 0; }
.question-choice-preview { min-block-size: 21rem; }
.question-choice { display: flex; align-items: baseline; gap: .4rem; }
.question-choice input { width: auto; }
.question-choice-group { font-weight: 600; margin-block: .45rem .2rem; }
.question-choice-option { margin-block-end: .25rem; }
.question-choice-preview small { margin-inline-start: .4rem; }
.question-choice-image {
  display: block;
  max-inline-size: 100%;
  object-fit: contain;
  margin-block: .35rem;
}
.question-choice-preview .question-choice-image { max-block-size: 18rem; }
.question-choice-option audio { display: block; max-inline-size: 100%; }
@media (max-width: 767px) {
  .question-choices-side { grid-template-columns: minmax(0, 1fr); }
}
</style>
