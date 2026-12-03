import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';

const encoder = new TextEncoder();
const FORM_BYTES = 256 * 1024;
const ANSWER_BYTES = 48 * 1024;
const EDIT_CHARACTERS = 10_000;
const CODE_CHARACTERS = 50_000;
const CHOICE_COUNT = 20;
const DISPLAY_LABEL_BYTES = 256;
const MEDIA_BYTES = 8 * 1024 * 1024;
const MEDIA_TOTAL_BYTES = 24 * 1024 * 1024;
const MEDIA_TEXT_BYTES = 2 * 1024 * 1024;
const MEDIA_COUNT = 32;
export const QUESTION_CHUNK_BYTES = 512 * 1024;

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
interface QuestionFields { id: string; label: string; required: boolean; help?: string; show_if?: Conditions; comment?: boolean }
export interface Choice { value: string; label: string; code?: string; lang?: string; group?: string }
interface Row extends Choice { default?: string }
export type ChoiceQuestion = QuestionFields & {
  type: 'single' | 'multi';
  options: Choice[];
  preview?: 'inline' | 'side';
  thumb?: number;
  allow_other?: boolean;
  default?: string | string[];
};
export type Question = QuestionFields & (
  { type: 'text'; default?: string } |
  { type: 'edit'; text?: string; rows?: number; mono?: boolean } |
  ChoiceQuestion |
  { type: 'rank'; options: Choice[]; default?: string[] } |
  { type: 'table'; options: Choice[]; rows: Row[]; default?: string; row_label?: string; pick_label?: string }
);
export interface QuestionForm { title: string; intro?: string; comments?: boolean; note?: boolean; questions: Question[] }
export interface QuestionMedium {
  id: number;
  mime: string;
  bytes: number;
  kind: 'image' | 'audio' | 'text' | 'markdown' | 'html';
}
export interface QuestionChoiceMedia { question: string; choice: string; image?: number; audio?: number }
export interface QuestionPresentation {
  choices: QuestionChoiceMedia[];
  views: { title: string; media: number }[];
  media: QuestionMedium[];
  warnings: number;
}
export interface QuestionAsset { blob: Blob; url?: string }
export interface PendingQuestion { question: QuestionSummary; form: QuestionForm; presentation?: QuestionPresentation }
export type TableAnswer = Record<string, string>;
export type QuestionAnswer = string | string[] | TableAnswer;
export type QuestionAnswers = Record<string, QuestionAnswer>;
export interface QuestionSubmission { answers: QuestionAnswers; other?: Record<string, string>; comments?: Record<string, string>; note?: string }
export type QuestionResponse = { id: UUID; run_id: UUID } &
  ({ action: 'answer' } & QuestionSubmission | { action: 'cancel' });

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

function trimmed(line: string): string { return line.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, ''); }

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
  const optional = ['help', 'show_if', 'comment'];
  switch (kind) {
    case 'text': optional.push('default'); break;
    case 'edit': optional.push('text', 'rows', 'mono'); break;
    case 'single':
    case 'multi': required.push('options'); optional.push('preview', 'thumb', 'allow_other', 'default'); break;
    case 'rank': required.push('options'); optional.push('default'); break;
    case 'table':
      required.push('options', 'rows');
      optional.push('default', 'row_label', 'pick_label');
      break;
    default: invalid();
  }
  const raw = optionalObject(value, required, optional);
  if (typeof raw.required !== 'boolean') invalid();
  if (Object.hasOwn(raw, 'comment') && (typeof raw.comment !== 'boolean' || (kind === 'text' && raw.comment))) invalid();
  const common = {
    ...(Object.hasOwn(raw, 'comment') ? { comment: raw.comment as boolean } : {}),
    id: identifier(raw.id),
    label: label(raw.label),
    required: raw.required,
    ...(Object.hasOwn(raw, 'help') ? { help: questionText(raw.help, 1024, true) } : {}),
    ...(Object.hasOwn(raw, 'show_if') ? { show_if: conditions(raw.show_if) } : {}),
  };
  if (kind === 'text') return { ...common, type: kind, ...(Object.hasOwn(raw, 'default') ? { default: questionText(raw.default, 2048, true) } : {}) };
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
    if (Object.hasOwn(raw, 'allow_other') && typeof raw.allow_other !== 'boolean') invalid();
    const accepted = new Set(options.map(item => item.value));
    const defaultValue = !Object.hasOwn(raw, 'default') ? undefined : kind === 'single'
      ? choiceId(raw.default, accepted)
      : unique(boundedArray(raw.default, 0, CHOICE_COUNT).map(item => choiceId(item, accepted)), id => id);
    if (Object.hasOwn(raw, 'preview') && preview !== 'inline' && preview !== 'side') invalid();
    return {
      ...common, type: kind, options,
      ...(Object.hasOwn(raw, 'allow_other') ? { allow_other: raw.allow_other as boolean } : {}),
      ...(defaultValue === undefined ? {} : { default: defaultValue }),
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
  const raw = optionalObject(value, ['title', 'questions'], ['intro', 'comments', 'note']);
  if (Object.hasOwn(raw, 'comments') && typeof raw.comments !== 'boolean') invalid();
  if (Object.hasOwn(raw, 'note') && typeof raw.note !== 'boolean') invalid();
  const form = {
    ...(Object.hasOwn(raw, 'comments') ? { comments: raw.comments as boolean } : {}),
    ...(Object.hasOwn(raw, 'note') ? { note: raw.note as boolean } : {}),
    title: label(raw.title),
    questions: unique(boundedArray(raw.questions, 1, 12).map(question), item => item.id),
    ...(Object.hasOwn(raw, 'intro') ? { intro: questionText(raw.intro, 1024, true) } : {}),
  };
  const ids = new Set(form.questions.map(field => field.id));
  if (form.questions.some(field => Object.keys(field.show_if ?? {}).some(id => !ids.has(id)))) invalid();
  if (encoder.encode(JSON.stringify(form)).length > FORM_BYTES) invalid();
  return form;
}

const mediumKinds = new Map<string, QuestionMedium['kind']>([
  ...['image/png', 'image/jpeg', 'image/gif', 'image/webp', 'image/avif', 'image/svg+xml'].map(mime => [mime, 'image'] as const),
  ...['audio/wav', 'audio/mpeg', 'audio/ogg', 'audio/mp4', 'audio/aac', 'audio/flac'].map(mime => [mime, 'audio'] as const),
  ['text/plain; charset=utf-8', 'text'],
  ['text/markdown; charset=utf-8', 'markdown'],
  ['text/html; charset=utf-8', 'html'],
]);

function presentation(value: unknown, form: QuestionForm): QuestionPresentation {
  const raw = object(value, ['choices', 'views', 'media', 'warnings']);
  const media = boundedArray(raw.media, 0, MEDIA_COUNT).map((value, id): QuestionMedium => {
    const item = object(value, ['mime', 'bytes']);
    const mime = text(item.mime, 32);
    const kind = mediumKinds.get(mime);
    if (!kind) invalid();
    const binary = kind === 'image' || kind === 'audio';
    return { id, kind, mime, bytes: integer(item.bytes, binary ? 1 : 0,
      kind === 'text' || kind === 'markdown' ? MEDIA_TEXT_BYTES : MEDIA_BYTES) };
  });
  if (media.reduce((total, item) => total + item.bytes, 0) > MEDIA_TOTAL_BYTES) invalid();
  const referenced = new Set<number>();
  function attach(value: unknown, expected?: QuestionMedium['kind']): number {
    const id = integer(value, 0, media.length - 1);
    const kind = media[id]!.kind;
    if (expected ? kind !== expected : kind === 'audio') invalid();
    referenced.add(id);
    return id;
  }
  const fields = new Map(form.questions.map(field => [field.id, field]));
  const choices = unique(boundedArray(raw.choices, 0, 12 * CHOICE_COUNT).map((value): QuestionChoiceMedia => {
    const item = optionalObject(value, ['question', 'choice'], ['image', 'audio']);
    const question = identifier(item.question);
    const choice = identifier(item.choice);
    const field = fields.get(question);
    if ((field?.type !== 'single' && field?.type !== 'multi') ||
        !field.options.some(option => option.value === choice)) invalid();
    const result = {
      question, choice,
      ...(Object.hasOwn(item, 'image') ? { image: attach(item.image, 'image') } : {}),
      ...(Object.hasOwn(item, 'audio') ? { audio: attach(item.audio, 'audio') } : {}),
    };
    if (result.image === undefined && result.audio === undefined) invalid();
    return result;
  }), item => `${item.question}/${item.choice}`);
  const views = boundedArray(raw.views, 0, 8).map(value => {
    const item = object(value, ['title', 'media']);
    return { title: label(item.title), media: attach(item.media) };
  });
  if (referenced.size !== media.length) invalid();
  return { choices, views, media, warnings: integer(raw.warnings, 0, MEDIA_COUNT - media.length) };
}

export function questionList(value: unknown): QuestionSummary[] {
  const raw = object(value, ['questions']);
  return unique(boundedArray(raw.questions, 0, 8).map(summary), item => item.id);
}

export function questionRead(value: unknown, expected: QuestionSummary): PendingQuestion {
  const raw = optionalObject(value, ['question', 'form'], ['presentation']);
  const item = summary(raw.question);
  const target = item.origin;
  const previous = expected.origin;
  if (item.id !== expected.id || target.workspace_id !== previous.workspace_id || target.tab_id !== previous.tab_id ||
      target.pane_id !== previous.pane_id || target.run_id !== previous.run_id) invalid();
  const parsed = form(raw.form);
  return { question: item, form: parsed,
    ...(Object.hasOwn(raw, 'presentation') ? { presentation: presentation(raw.presentation, parsed) } : {}) };
}

export function questionMediaRequest(item: PendingQuestion, medium: QuestionMedium, offset: number) {
  return {
    question_id: item.question.id, run_id: item.question.origin.run_id, media_id: medium.id,
    offset: integer(offset, 0, Math.max(0, medium.bytes - 1)),
  };
}

export function questionMediaChunk(value: unknown, item: PendingQuestion, medium: QuestionMedium, offset: number): Uint8Array {
  const expected = questionMediaRequest(item, medium, offset);
  const raw = object(value, ['question_id', 'run_id', 'media_id', 'offset', 'total', 'data_base64']);
  if (raw.question_id !== expected.question_id || raw.run_id !== expected.run_id ||
      raw.media_id !== expected.media_id || raw.offset !== expected.offset || raw.total !== medium.bytes) invalid();
  const count = Math.min(medium.bytes - offset, QUESTION_CHUNK_BYTES);
  const encoded = raw.data_base64;
  if (typeof encoded !== 'string' || encoded.length !== Math.ceil(count * 4 / 3) ||
      !/^[A-Za-z0-9_-]*$/.test(encoded)) invalid();
  const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';
  const remainder = count % 3;
  if (remainder && alphabet.indexOf(encoded.at(-1)!) % (remainder === 1 ? 16 : 4) !== 0) invalid();
  const binary = atob(encoded.replaceAll('-', '+').replaceAll('_', '/'));
  if (binary.length !== count) invalid();
  const decoded = new Uint8Array(count);
  for (let index = 0; index < count; index++) decoded[index] = binary.charCodeAt(index);
  return decoded;
}

export function initialQuestionAnswers(form?: QuestionForm): QuestionAnswers {
  const draft: QuestionAnswers = Object.create(null);
  for (const field of form?.questions ?? []) {
    if (field.type === 'single' && typeof field.default === 'string') draft[field.id] = field.default;
    if (field.type === 'multi') draft[field.id] = Array.isArray(field.default) ? field.default.slice() : [];
    if (field.type === 'text') draft[field.id] = field.default ?? '';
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

export function visibleQuestions(form: QuestionForm, answers: QuestionAnswers, other: Record<string, string> = Object.create(null)): Question[] {
  const visible: Question[] = [];
  const seen = new Map<string, string | string[]>();
  for (const field of form.questions) {
    const matches = Object.entries(field.show_if ?? {}).every(([id, candidates]) => {
      const given = seen.get(id);
      return candidates.some(candidate => Array.isArray(given) ? given.includes(candidate) : given === candidate);
    });
    if (!matches) continue;
    visible.push(field);
    const extra = Object.hasOwn(other, field.id) ? trimmed(other[field.id]!) : undefined;
    if ((field.type === 'single' || field.type === 'multi') && field.allow_other && extra) {
      const answer = answers[field.id];
      seen.set(field.id, field.type === 'multi' && Array.isArray(answer) ? [...answer, extra] : extra);
      continue;
    }
    if (!Object.hasOwn(answers, field.id)) continue;
    const answer = answers[field.id];
    if (typeof answer === 'string' && (field.type !== 'text' || answer !== '')) {
      seen.set(field.id, field.type === 'edit' ? answer.replace(/\p{White_Space}+$/u, '') : answer);
    } else if (Array.isArray(answer)) {
      seen.set(field.id, answer);
    }
  }
  return visible;
}

export function questionResponse(item: PendingQuestion, submission?: QuestionSubmission): QuestionResponse {
  const base = { id: item.question.id, run_id: item.question.origin.run_id };
  if (submission === undefined) return { ...base, action: 'cancel' };
  const { answers, other = Object.create(null), comments = Object.create(null), note } = submission;
  const fields = new Set(item.form.questions.map(field => field.id));
  if ([answers, other, comments].some(map => Object.keys(map).some(id => !fields.has(id)))) invalid();
  const checked: QuestionAnswers = Object.create(null);
  const extras: Record<string, string> = Object.create(null);
  const remarks: Record<string, string> = Object.create(null);
  for (const field of visibleQuestions(item.form, answers, other)) {
    const extra = Object.hasOwn(other, field.id) ? questionText(other[field.id], 2048, true) : undefined;
    if (extra !== undefined) {
      if ((field.type !== 'single' && field.type !== 'multi') || !field.allow_other || blank(extra) || field.options.some(option => option.value === trimmed(extra))) invalid();
      extras[field.id] = extra;
    }
    if (Object.hasOwn(comments, field.id)) {
      if (field.type === 'text' || !(field.comment ?? item.form.comments ?? false)) invalid();
      const comment = questionText(comments[field.id], 2048, true);
      if (!blank(comment)) remarks[field.id] = comment;
    }
    if (!Object.hasOwn(answers, field.id)) {
      if ((field.required && extra === undefined) || field.type === 'edit' || field.type === 'rank' || field.type === 'table') invalid();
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
        if (extra !== undefined) invalid();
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
        const selected = unique(boundedArray(value, field.required && extra === undefined ? 1 : 0, CHOICE_COUNT)
          .map(item => choiceId(item, expected)), id => id);
        if (selected.length) checked[field.id] = field.options.filter(option => selected.includes(option.value)).map(option => option.value);
      }
    }
  }
  if (note !== undefined && !item.form.note) invalid();
  const checkedNote = note === undefined ? undefined : questionText(note, 2048, true);
  const result: QuestionSubmission = { answers: checked,
    ...(Object.keys(extras).length ? { other: extras } : {}),
    ...(Object.keys(remarks).length ? { comments: remarks } : {}),
    ...(checkedNote !== undefined && !blank(checkedNote) ? { note: checkedNote } : {}),
  };
  const size = encoder.encode(JSON.stringify(result)).length - encoder.encode('{"answers":').length - 1;
  if (size > ANSWER_BYTES) invalid();
  return { ...base, action: 'answer', ...result };
}

export function questionAccepted(value: unknown): void {
  if (object(value, ['accepted']).accepted !== true) invalid();
}

export function questionChanged(value: unknown): boolean {
  if (!value || typeof value !== 'object' || !('event' in value) || value.event !== 'questions_changed') return false;
  object(value, ['event']);
  return true;
}
