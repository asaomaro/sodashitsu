<script setup lang="ts">
import { computed, ref, useId } from 'vue';
import { choiceGroups, type ChoiceQuestion, type QuestionAnswer } from '../pane-questions';
import PaneQuestionCode from './PaneQuestionCode.vue';

const props = defineProps<{ field: ChoiceQuestion; answer?: QuestionAnswer; description?: string }>();
const emit = defineEmits<{
  pick: [value: string | undefined];
  toggle: [value: string, checked: boolean];
}>();
const radioName = useId();
const hovered = ref<string>();
const focused = ref<string>();
const preview = ref<HTMLElement>();
const groups = computed(() => choiceGroups(props.field.options));
const side = computed(() => props.field.preview !== 'inline' && props.field.options.some(option => option.code !== undefined));
const shown = computed(() => {
  const { options } = props.field;
  return options.find(option => option.value === (hovered.value ?? focused.value)) ??
    options.find(option => selected(option.value)) ?? options[0];
});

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
        <input type="radio" :name="radioName" :checked="answer === undefined" @change="emit('pick', undefined)">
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
          <PaneQuestionCode v-if="!side && choice.code !== undefined" :code="choice.code" :lang="choice.lang" />
        </div>
      </div>
    </div>
    <aside v-if="side && shown" ref="preview" class="question-choice-preview" aria-label="選択肢のプレビュー" @focusout="leaveChoice">
      <strong>{{ shown.label }}</strong>
      <small v-if="shown.lang">{{ shown.lang }}</small>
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
@media (max-width: 767px) {
  .question-choices-side { grid-template-columns: minmax(0, 1fr); }
}
</style>
