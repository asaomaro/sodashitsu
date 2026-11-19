import { object, ProtocolError, text, uuid, type UUID } from './protocol';

const encoder = new TextEncoder();
const FORM_BYTES = 16 * 1024;
const ANSWER_BYTES = 8 * 1024;
const DISPLAY_LABEL_BYTES = 256;

export interface QuestionOrigin {
  workspace_id: UUID;
  tab_id: UUID;
  pane_id: UUID;
  run_id: UUID;
  workspace_label: string;
  tab_label: string;
  pane_label: string | null;
}
export interface QuestionSummary { id: UUID; origin: QuestionOrigin }
interface QuestionFields { id: string; label: string; required: boolean; help?: string }
interface Choice { value: string; label: string }
export type Question = QuestionFields & (
  { type: 'text' } | { type: 'single' | 'multi'; options: Choice[] }
);
export interface QuestionForm { title: string; intro?: string; questions: Question[] }
export interface PendingQuestion { question: QuestionSummary; form: QuestionForm }
export type QuestionAnswers = Record<string, string | string[]>;
export type QuestionResponse = { id: UUID; run_id: UUID } &
  ({ action: 'answer'; answers: QuestionAnswers } | { action: 'cancel' });

function invalid(): never { throw new ProtocolError(); }

function optionalObject(value: unknown, required: string[], optional: string[]): Record<string, unknown> {
  if (!value || typeof value !== 'object' || Array.isArray(value)) invalid();
  return object(value, [...required, ...optional.filter(key => Object.hasOwn(value, key))]);
}

function unique<T>(items: T[], key: (item: T) => string): T[] {
  if (new Set(items.map(key)).size !== items.length) invalid();
  return items;
}

function boundedArray(value: unknown, minimum: number, maximum: number): unknown[] {
  if (!Array.isArray(value) || value.length < minimum || value.length > maximum) invalid();
  return value;
}

function identifier(value: unknown): string {
  const id = text(value, 64);
  if (!/^[A-Za-z0-9_-]+$/.test(id)) invalid();
  return id;
}

function displayLabel(value: unknown): string {
  const label = text(value, DISPLAY_LABEL_BYTES);
  if (label.includes('\0')) invalid();
  return label;
}

function questionText(value: unknown, limit: number, multiline: boolean): string {
  const line = text(value, limit);
  for (const character of line) {
    if (/\p{Cc}/u.test(character) && !(multiline && (character === '\n' || character === '\t'))) invalid();
  }
  return line;
}

function blank(line: string): boolean { return /^\p{White_Space}*$/u.test(line); }

function label(value: unknown): string {
  const string = questionText(value, 256, false);
  if (blank(string)) invalid();
  return string;
}

function origin(value: unknown): QuestionOrigin {
  const raw = object(value, ['workspace_id', 'tab_id', 'pane_id', 'run_id', 'workspace_label', 'tab_label', 'pane_label']);
  return {
    workspace_id: uuid(raw.workspace_id),
    tab_id: uuid(raw.tab_id),
    pane_id: uuid(raw.pane_id),
    run_id: uuid(raw.run_id),
    workspace_label: displayLabel(raw.workspace_label),
    tab_label: displayLabel(raw.tab_label),
    pane_label: raw.pane_label === null ? null : displayLabel(raw.pane_label),
  };
}

function summary(value: unknown): QuestionSummary {
  const raw = object(value, ['id', 'origin']);
  return { id: uuid(raw.id), origin: origin(raw.origin) };
}

function choice(value: unknown): Choice {
  const raw = object(value, ['value', 'label']);
  return { value: identifier(raw.value), label: label(raw.label) };
}

function question(value: unknown): Question {
  const raw = optionalObject(value, ['id', 'label', 'type', 'required'], ['help', 'options']);
  if (typeof raw.required !== 'boolean') invalid();
  const common = {
    id: identifier(raw.id),
    label: label(raw.label),
    required: raw.required,
    ...(Object.hasOwn(raw, 'help') ? { help: questionText(raw.help, 1024, true) } : {}),
  };
  if (raw.type === 'text' && !Object.hasOwn(raw, 'options')) return { ...common, type: 'text' };
  if (raw.type !== 'single' && raw.type !== 'multi') invalid();
  const options = unique(boundedArray(raw.options, 1, 20).map(choice), item => item.value);
  return { ...common, type: raw.type, options };
}

function form(value: unknown): QuestionForm {
  const raw = optionalObject(value, ['title', 'questions'], ['intro']);
  const form = {
    title: label(raw.title),
    questions: unique(boundedArray(raw.questions, 1, 12).map(question), item => item.id),
    ...(Object.hasOwn(raw, 'intro') ? { intro: questionText(raw.intro, 1024, true) } : {}),
  };
  if (encoder.encode(JSON.stringify(form)).length > FORM_BYTES) invalid();
  return form;
}

export function questionList(value: unknown): QuestionSummary[] {
  const raw = object(value, ['questions']);
  return unique(boundedArray(raw.questions, 0, 8).map(summary), item => item.id);
}

export function questionRead(value: unknown, expected: QuestionSummary): PendingQuestion {
  const raw = object(value, ['question', 'form']);
  const item = summary(raw.question);
  const target = item.origin;
  const previous = expected.origin;
  if (item.id !== expected.id || target.workspace_id !== previous.workspace_id || target.tab_id !== previous.tab_id ||
      target.pane_id !== previous.pane_id || target.run_id !== previous.run_id) invalid();
  return { question: item, form: form(raw.form) };
}

export function questionResponse(item: PendingQuestion, answers?: QuestionAnswers): QuestionResponse {
  const base = { id: item.question.id, run_id: item.question.origin.run_id };
  if (answers === undefined) return { ...base, action: 'cancel' };
  const fields = new Set(item.form.questions.map(field => field.id));
  if (Object.keys(answers).some(id => !fields.has(id))) invalid();
  const checked: QuestionAnswers = Object.create(null);
  for (const field of item.form.questions) {
    if (!Object.hasOwn(answers, field.id)) {
      if (field.required) invalid();
      continue;
    }
    const value = answers[field.id];
    if (field.type === 'text') {
      const input = questionText(value, 2048, true);
      if (field.required && blank(input)) invalid();
      if (input !== '' || field.required) checked[field.id] = input;
    } else {
      const expected = new Set(field.options.map(option => option.value));
      if (field.type === 'single') {
        const chosen = identifier(value);
        if (!expected.has(chosen)) invalid();
        checked[field.id] = chosen;
      } else {
        const chosen = unique(boundedArray(value, field.required ? 1 : 0, 20).map(identifier), id => id);
        if (chosen.some(id => !expected.has(id))) invalid();
        checked[field.id] = chosen;
      }
    }
  }
  if (encoder.encode(JSON.stringify(checked)).length > ANSWER_BYTES) invalid();
  return { ...base, action: 'answer', answers: checked };
}

export function questionAccepted(value: unknown): void {
  if (object(value, ['accepted']).accepted !== true) invalid();
}

export function questionChanged(value: unknown): boolean {
  if (!value || typeof value !== 'object' || !('event' in value) || value.event !== 'questions_changed') return false;
  object(value, ['event']);
  return true;
}
