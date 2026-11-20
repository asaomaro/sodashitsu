import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';

const encoder = new TextEncoder();
const FORM_BYTES = 256 * 1024;
const ANSWER_BYTES = 48 * 1024;
const EDIT_CHARACTERS = 10_000;
const CODE_CHARACTERS = 50_000;
const CHOICE_COUNT = 20;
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
type Conditions = Record<string, string[]>;
interface QuestionFields { id: string; label: string; required: boolean; help?: string; show_if?: Conditions }
export interface Choice { value: string; label: string; code?: string; lang?: string; group?: string }
interface Row extends Choice { default?: string }
export type ChoiceQuestion = QuestionFields & {
  type: 'single' | 'multi';
  options: Choice[];
  preview?: 'inline' | 'side';
  thumb?: number;
};
export type Question = QuestionFields & (
  { type: 'text' } |
  { type: 'edit'; text?: string; rows?: number; mono?: boolean } |
  ChoiceQuestion |
  { type: 'rank'; options: Choice[]; default?: string[] } |
  { type: 'table'; options: Choice[]; rows: Row[]; default?: string; row_label?: string; pick_label?: string }
);
export interface QuestionForm { title: string; intro?: string; questions: Question[] }
export interface PendingQuestion { question: QuestionSummary; form: QuestionForm }
export type TableAnswer = Record<string, string>;
export type QuestionAnswer = string | string[] | TableAnswer;
export type QuestionAnswers = Record<string, QuestionAnswer>;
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

function editText(value: unknown): string {
  const line = questionText(value, EDIT_CHARACTERS * 4, true);
  let length = 0;
  for (const _character of line) {
    if (++length > EDIT_CHARACTERS) invalid();
  }
  return line;
}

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
  const raw = optionalObject(value, ['value', 'label'], ['code', 'lang', 'group']);
  let code: string | undefined;
  if (Object.hasOwn(raw, 'code')) {
    code = text(raw.code, CODE_CHARACTERS * 4);
    let points = 0;
    for (const _character of code) if (++points > CODE_CHARACTERS) invalid();
  }
  return {
    value: identifier(raw.value), label: label(raw.label),
    ...(code === undefined ? {} : { code }),
    ...(Object.hasOwn(raw, 'lang') ? { lang: questionText(raw.lang, 40, false) } : {}),
    ...(Object.hasOwn(raw, 'group') ? { group: label(raw.group) } : {}),
  };
}

export function choiceGroups(options: Choice[]): { group?: string; options: Choice[] }[] {
  const groups: { group?: string; options: Choice[] }[] = [];
  for (const option of options) {
    const last = groups.at(-1);
    if (last && last.group === option.group) last.options.push(option);
    else groups.push({ group: option.group, options: [option] });
  }
  return groups;
}

function choiceId(value: unknown, accepted: Set<string>): string {
  const id = identifier(value);
  if (!accepted.has(id)) invalid();
  return id;
}

function orderedChoices(value: unknown, accepted: Set<string>): string[] {
  return unique(boundedArray(value, accepted.size, accepted.size)
    .map(item => choiceId(item, accepted)), id => id);
}

function conditions(value: unknown): Conditions {
  if (!value || typeof value !== 'object' || Array.isArray(value)) invalid();
  const result: Conditions = Object.create(null);
  for (const [id, candidates] of Object.entries(value)) {
    result[identifier(id)] = boundedArray(candidates, 1, 2048).map(candidate => text(candidate, FORM_BYTES));
  }
  return result;
}

function question(value: unknown): Question {
  if (!value || typeof value !== 'object' || !Object.hasOwn(value, 'type')) invalid();
  const kind = (value as Record<string, unknown>).type;
  const required = ['id', 'label', 'type', 'required'];
  const optional = ['help', 'show_if'];
  switch (kind) {
    case 'text': break;
    case 'edit': optional.push('text', 'rows', 'mono'); break;
    case 'single':
    case 'multi': required.push('options'); optional.push('preview', 'thumb'); break;
    case 'rank': required.push('options'); optional.push('default'); break;
    case 'table':
      required.push('options', 'rows');
      optional.push('default', 'row_label', 'pick_label');
      break;
    default: invalid();
  }
  const raw = optionalObject(value, required, optional);
  if (typeof raw.required !== 'boolean') invalid();
  const common = {
    id: identifier(raw.id),
    label: label(raw.label),
    required: raw.required,
    ...(Object.hasOwn(raw, 'help') ? { help: questionText(raw.help, 1024, true) } : {}),
    ...(Object.hasOwn(raw, 'show_if') ? { show_if: conditions(raw.show_if) } : {}),
  };
  if (kind === 'text') return { ...common, type: kind };
  if (kind === 'edit') {
    const mono = raw.mono;
    if (Object.hasOwn(raw, 'mono') && typeof mono !== 'boolean') invalid();
    return {
      ...common,
      type: kind,
      ...(Object.hasOwn(raw, 'text') ? { text: editText(raw.text) } : {}),
      ...(Object.hasOwn(raw, 'rows') ? { rows: integer(raw.rows, 1, 60) } : {}),
      ...(typeof mono === 'boolean' ? { mono } : {}),
    };
  }
  const options = unique(boundedArray(raw.options, 1, CHOICE_COUNT).map(choice), item => item.value);
  if (kind === 'single' || kind === 'multi') {
    const preview = raw.preview;
    if (Object.hasOwn(raw, 'preview') && preview !== 'inline' && preview !== 'side') invalid();
    return {
      ...common, type: kind, options,
      ...(preview === 'inline' || preview === 'side' ? { preview } : {}),
      ...(Object.hasOwn(raw, 'thumb') ? { thumb: integer(raw.thumb, 20, 2000) } : {}),
    };
  }
  if (options.some(option => option.code !== undefined || option.lang !== undefined ||
    (kind === 'rank' && option.group !== undefined))) invalid();
  const accepted = new Set(options.map(item => item.value));
  if (kind === 'rank') {
    return {
      ...common, type: kind, options,
      ...(Object.hasOwn(raw, 'default') ? { default: orderedChoices(raw.default, accepted) } : {}),
    };
  }
  const rows = unique(boundedArray(raw.rows, 1, CHOICE_COUNT).map(value => {
    const row = optionalObject(value, ['value', 'label'], ['default']);
    return {
      value: identifier(row.value), label: label(row.label),
      ...(Object.hasOwn(row, 'default') ? { default: choiceId(row.default, accepted) } : {}),
    };
  }), row => row.value);
  return {
    ...common, type: 'table', options, rows,
    ...(Object.hasOwn(raw, 'default') ? { default: choiceId(raw.default, accepted) } : {}),
    ...(Object.hasOwn(raw, 'row_label') ? { row_label: label(raw.row_label) } : {}),
    ...(Object.hasOwn(raw, 'pick_label') ? { pick_label: label(raw.pick_label) } : {}),
  };
}

function form(value: unknown): QuestionForm {
  const raw = optionalObject(value, ['title', 'questions'], ['intro']);
  const form = {
    title: label(raw.title),
    questions: unique(boundedArray(raw.questions, 1, 12).map(question), item => item.id),
    ...(Object.hasOwn(raw, 'intro') ? { intro: questionText(raw.intro, 1024, true) } : {}),
  };
  const ids = new Set(form.questions.map(field => field.id));
  if (form.questions.some(field => Object.keys(field.show_if ?? {}).some(id => !ids.has(id)))) invalid();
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

export function initialQuestionAnswers(form?: QuestionForm): QuestionAnswers {
  const draft: QuestionAnswers = Object.create(null);
  for (const field of form?.questions ?? []) {
    if (field.type === 'edit') draft[field.id] = field.text ?? '';
    if (field.type === 'rank') draft[field.id] = field.default?.slice() ?? field.options.map(item => item.value);
    if (field.type === 'table') {
      const values: TableAnswer = Object.create(null);
      for (const row of field.rows) values[row.value] = row.default ?? field.default ?? field.options[0]!.value;
      draft[field.id] = values;
    }
  }
  return draft;
}

export function visibleQuestions(form: QuestionForm, answers: QuestionAnswers): Question[] {
  const visible: Question[] = [];
  const seen = new Map<string, string | string[]>();
  for (const field of form.questions) {
    const matches = Object.entries(field.show_if ?? {}).every(([id, candidates]) => {
      const given = seen.get(id);
      return candidates.some(candidate => Array.isArray(given) ? given.includes(candidate) : given === candidate);
    });
    if (!matches) continue;
    visible.push(field);
    if (!Object.hasOwn(answers, field.id)) continue;
    const answer = answers[field.id];
    if (typeof answer === 'string' && (field.type !== 'text' || answer !== '' || field.required)) {
      seen.set(field.id, field.type === 'edit' ? answer.replace(/\p{White_Space}+$/u, '') : answer);
    } else if (Array.isArray(answer)) {
      seen.set(field.id, answer);
    }
  }
  return visible;
}

export function questionResponse(item: PendingQuestion, answers?: QuestionAnswers): QuestionResponse {
  const base = { id: item.question.id, run_id: item.question.origin.run_id };
  if (answers === undefined) return { ...base, action: 'cancel' };
  const fields = new Set(item.form.questions.map(field => field.id));
  if (Object.keys(answers).some(id => !fields.has(id))) invalid();
  const checked: QuestionAnswers = Object.create(null);
  for (const field of visibleQuestions(item.form, answers)) {
    if (!Object.hasOwn(answers, field.id)) {
      if (field.required || field.type === 'edit' || field.type === 'rank' || field.type === 'table') invalid();
      continue;
    }
    const value = answers[field.id];
    if (field.type === 'text') {
      const input = questionText(value, 2048, true);
      if (field.required && blank(input)) invalid();
      if (input !== '' || field.required) checked[field.id] = input;
    } else if (field.type === 'edit') {
      const input = editText(value);
      if (field.required && blank(input)) invalid();
      checked[field.id] = input;
    } else {
      const expected = new Set(field.options.map(option => option.value));
      if (field.type === 'single') {
        checked[field.id] = choiceId(value, expected);
      } else if (field.type === 'rank') {
        checked[field.id] = orderedChoices(value, expected);
      } else if (field.type === 'table') {
        const rowIds = field.rows.map(row => row.value);
        const input = object(value, rowIds);
        const rows: TableAnswer = Object.create(null);
        for (const row of rowIds) rows[row] = choiceId(input[row], expected);
        checked[field.id] = rows;
      } else {
        checked[field.id] = unique(boundedArray(value, field.required ? 1 : 0, CHOICE_COUNT)
          .map(item => choiceId(item, expected)), id => id);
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
