import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
import { ProtocolError } from '../src/protocol';
import { initialQuestionAnswers, questionAccepted, questionChanged, questionList, questionMediaChunk, questionRead, questionResponse as submitQuestion, visibleQuestions, type PendingQuestion, type QuestionAnswers } from '../src/pane-questions';

const questionResponse = (item: PendingQuestion, answers?: QuestionAnswers) => submitQuestion(item, answers === undefined ? undefined : { answers });

const id = (n: number) => `a1c21809-325a-4190-8012-${String(n).padStart(12, '0')}`;
const origin = {
  workspace_id: id(1), tab_id: id(2), pane_id: id(3), run_id: id(4),
  workspace_label: '空間', tab_label: '作業', pane_label: null,
};
const entry = { id: id(5), origin };
const options = [{ value: 'a', label: '<b>A</b>' }, { value: 'b', label: 'B' }];
const fields = [
  { type: 'text', id: 'say', label: 'メモ', required: true },
  { type: 'single', id: 'choose', label: '選択', required: false, options },
  { type: 'multi', id: '__proto__', label: '複数', required: true, options },
];
const open = (questions: unknown[] = fields, reply: unknown = entry) =>
  questionRead({ question: reply, form: { title: '判断', intro: '一行目\n二行目', questions } }, entry);

describe('pane questions wire', () => {

  it('shares defaults, visibility and raw submission with the six-kind Rust fixture', () => {
    const fixture = JSON.parse(readFileSync(new URL('../../fixtures/questions/text-form.json', import.meta.url), 'utf8'));
    const pending = questionRead({ question: entry, form: fixture.form }, entry);
    expect(initialQuestionAnswers(pending.form)).toEqual(fixture.initial);
    expect(visibleQuestions(pending.form, fixture.initial).map(field => field.id)).toEqual(fixture.initial_visible);
    expect(visibleQuestions(pending.form, fixture.submission.answers, fixture.submission.other).map(field => field.id)).toEqual(fixture.visible);
    expect(submitQuestion(pending, fixture.submission)).toEqual({ id: entry.id, run_id: origin.run_id, action: 'answer', ...fixture.submission });
    const normalized = { ...fixture.submission, answers: { ...fixture.submission.answers, edit: fixture.submission.answers.edit.replace(/\p{White_Space}+$/u, '') },
      other: Object.fromEntries(Object.entries(fixture.submission.other).map(([id, value]) => [id, (value as string).replace(/^\p{White_Space}+|\p{White_Space}+$/gu, '')])),
      comments: { targets: 'comment' }, note: 'note', status: 'answered', edited: ['edit'] };
    expect(normalized).toEqual(fixture.outcome);
    for (const invalid of fixture.invalid_submissions.slice(0, 2)) expect(() => submitQuestion(pending, invalid)).toThrow(ProtocolError);
    const hidden = submitQuestion(pending, { ...fixture.submission, answers: { ...fixture.submission.answers, mode: 'a' }, other: {}, comments: { targets: ' ', text: 'stale' }, note: ' ' });
    expect(hidden).toMatchObject({ answers: { targets: ['a'] } });
    if (hidden.action !== 'answer') throw new Error('expected answer');
    expect(hidden.answers).not.toHaveProperty('text');
    expect(hidden.comments).toBeUndefined();
    expect(hidden.note).toBeUndefined();
  });

  it('validates supplemental values, overrides and the combined byte budget', () => {
    const form = { title: '補足', comments: true, note: true, questions: [
      { id: '__proto__', type: 'single', label: '選択', required: true, options, allow_other: true, comment: false },
      { id: 'many', type: 'multi', label: '複数', required: true, options, allow_other: true },
      ...Array.from({ length: 10 }, (_, i) => ({ id: `edit${i}`, type: 'edit', label: `編集${i}`, required: false })),
    ] };
    const pending = questionRead({ question: entry, form }, entry);
    const answers = initialQuestionAnswers(pending.form);
    const other = Object.assign(Object.create(null), { ['__proto__']: ' custom ', many: 'extra' });
    const response = submitQuestion(pending, { answers, other, comments: { many: '  comment  ' }, note: '  note  ' });
    expect(response).toMatchObject({ other, comments: { many: '  comment  ' }, note: '  note  ' });
    if (response.action !== 'answer') throw new Error('expected answer');
    expect(Object.hasOwn(response.answers, 'many')).toBe(false);
    expect(() => submitQuestion(pending, { answers, other: { ...other, many: ' a ' } })).toThrow(ProtocolError);
    expect(() => submitQuestion(pending, { answers, other: { ...other, many: '  ' } })).toThrow(ProtocolError);
    expect(() => submitQuestion(pending, { answers, other, comments: { ['__proto__']: 'not allowed' } })).toThrow(ProtocolError);
    const large = Object.assign(Object.create(null), answers);
    for (let i = 0; i < 10; i++) large[`edit${i}`] = '\n'.repeat(2400);
    expect(() => submitQuestion(pending, { answers: large, other })).not.toThrow();
    large.edit9 += '\n'.repeat(2100);
    expect(() => submitQuestion(pending, { answers: large, other })).toThrow(ProtocolError);
  });

  it('omits empty multi selections while enforcing required answers', () => {
    const field = { type: 'multi', id: 'many', label: 'Many', required: false, allow_other: true, options };
    const optional = open([field]);
    const answers = initialQuestionAnswers(optional.form);
    expect(answers.many).toEqual([]);
    expect(submitQuestion(optional, { answers })).toEqual({ id: entry.id, run_id: origin.run_id, action: 'answer', answers: {} });
    expect(submitQuestion(optional, { answers, other: { many: 'extra' } })).toEqual({
      id: entry.id, run_id: origin.run_id, action: 'answer', answers: {}, other: { many: 'extra' },
    });
    const required = open([{ ...field, required: true }]);
    expect(() => submitQuestion(required, { answers })).toThrow(ProtocolError);
    expect(submitQuestion(required, { answers, other: { many: 'extra' } })).toEqual({
      id: entry.id, run_id: origin.run_id, action: 'answer', answers: {}, other: { many: 'extra' },
    });
  });

  it('empty required text does not satisfy an empty-string condition', () => {
    const pending = open([
      { id: 'first', type: 'text', label: 'First', required: true },
      { id: 'follow', type: 'text', label: 'Follow', required: false, show_if: { first: [''] } },
    ]);
    const draft = initialQuestionAnswers(pending.form);
    expect(draft.first).toBe('');
    expect(visibleQuestions(pending.form, draft).map(field => field.id)).toEqual(['first']);
    expect(() => submitQuestion(pending, { answers: draft })).toThrow(ProtocolError);
  });

  it('strictly correlates every medium and its canonical chunk length and keys', () => {
    const reply = {
      question: entry, form: { title: '確認', questions: fields },
      presentation: {
        choices: [{ question: 'choose', choice: 'a', image: 0 }],
        views: [{ title: '空の文面', media: 1 }],
        media: [{ mime: 'image/png', bytes: 1 }, { mime: 'text/plain; charset=utf-8', bytes: 0 }],
        warnings: 0,
      },
    };
    const pending = questionRead(reply, entry);
    const medium = pending.presentation!.media[0]!;
    const chunk = { question_id: entry.id, run_id: origin.run_id, media_id: 0, offset: 0, total: 1, data_base64: '_w' };
    expect(questionMediaChunk(chunk, pending, medium, 0)).toEqual(new Uint8Array([255]));
    const empty = pending.presentation!.media[1]!;
    expect(questionMediaChunk({ ...chunk, media_id: 1, total: 0, data_base64: '' }, pending, empty, 0)).toHaveLength(0);
    for (const invalid of [
      { ...chunk, question_id: id(12) }, { ...chunk, run_id: id(12) }, { ...chunk, media_id: 1 },
      { ...chunk, offset: 1 }, { ...chunk, total: 2 }, { ...chunk, data_base64: '_' },
      { ...chunk, data_base64: '_x' }, { ...chunk, data_base64: '/w' }, { ...chunk, data_base64: '_w==' },
    ]) expect(() => questionMediaChunk(invalid, pending, medium, 0)).toThrow(ProtocolError);
    for (const invalid of [
      { ...reply.presentation, media: [{ mime: 'image/png', bytes: 0 }] },
      { ...reply.presentation, choices: [{ question: 'choose', choice: 'bogus', image: 0 }] },
      { ...reply.presentation, choices: [{ question: 'choose', choice: 'a', image: 1 }] },
      { ...reply.presentation, media: [{ mime: 'octet-stream', bytes: 1 }] },
      { ...reply.presentation, warnings: 31 },
    ]) expect(() => questionRead({ ...reply, presentation: invalid }, entry)).toThrow(ProtocolError);
  });

  it('uses only visible earlier answers and shares conditional cases with Rust', () => {
    const fixture: {
      form: unknown;
      cases: { name: string; draft: QuestionAnswers; answers: QuestionAnswers; visible: string[]; emptyOptionalText?: string }[];
    } = JSON.parse(readFileSync(new URL('../../fixtures/questions/conditions.json', import.meta.url), 'utf8'));
    const pending = questionRead({ question: entry, form: fixture.form }, entry);
    for (const item of fixture.cases) {
      expect(visibleQuestions(pending.form, item.draft).map(field => field.id), item.name).toEqual(item.visible);
      expect(questionResponse(pending, item.draft), item.name).toEqual({
        id: entry.id, run_id: origin.run_id, action: 'answer', answers: { ...item.answers, ...(Array.isArray(item.answers['__proto__']) ? { ['__proto__']: pending.form.questions.find(field => field.id === '__proto__')!.type === 'multi' ? (pending.form.questions.find(field => field.id === '__proto__') as { options: {value: string}[] }).options.filter(option => (item.answers['__proto__'] as string[]).includes(option.value)).map(option => option.value) : item.answers['__proto__'] } : {}) },
      });
      if (item.emptyOptionalText) {
        const omitted = { ...item.draft };
        delete omitted[item.emptyOptionalText];
        expect(visibleQuestions(pending.form, omitted).map(field => field.id)).toEqual(item.visible);
        expect(questionResponse(pending, omitted)).toEqual(questionResponse(pending, item.draft));
      }
    }
    const { follow: _follow, ...missing } = fixture.cases[1]!.draft;
    expect(() => questionResponse(pending, missing)).toThrow(ProtocolError);
  });

  it('accepts only canonical condition candidates and known dependency IDs from the server', () => {
    for (const show_if of [null, ['say'], { say: 'x' }, { say: [] }, { say: [1] }, { unknown: ['x'] }]) {
      expect(() => open([fields[0], { ...fields[1], show_if }])).toThrow(ProtocolError);
    }
    expect(open([{ ...fields[0], show_if: { choose: ['a'] } }, fields[1]])).toBeDefined();
  });

  it('parses bounded rows and literal text, and correlates the current question and source IDs', () => {
    expect(questionList({ questions: [entry] })).toEqual([entry]);
    expect(open().form.questions[1]).toMatchObject({ options });
    for (const invalid of [
      { ...entry, id: id(6) },
      { ...entry, origin: { ...origin, run_id: id(7) } },
      { ...entry, origin: { ...origin, pane_id: id(7) } },
      { ...entry, origin: { ...origin, tab_id: id(7) } },
      { ...entry, origin: { ...origin, workspace_id: id(7) } },
      { ...entry, origin: { ...origin, pane_label: 'あ'.repeat(86) } },
      { ...entry, origin: { ...origin, pane_label: 'a\0b' } },
    ]) expect(() => open(fields, invalid)).toThrow(ProtocolError);
    expect(() => questionList({ questions: [entry, entry] })).toThrow(ProtocolError);
    expect(() => questionList({ questions: Array.from({ length: 9 }, (_, i) => ({ ...entry, id: id(i + 20) })) })).toThrow(ProtocolError);
    expect(questionChanged({ event: 'questions_changed' })).toBe(true);
    expect(questionChanged({ event: 'state_changed' })).toBe(false);
    expect(() => questionChanged({ event: 'questions_changed', title: 'private' })).toThrow(ProtocolError);
  });

  it('rejects unknown, repeated and invalid fields and counts real UTF-8 JSON bytes', () => {
    for (const question of [
      { ...fields[0], type: 'edit', rows: 61 },
      { ...fields[0], options: [] },
      { ...fields[0], html: '<b>content</b>' },
      { ...fields[0], label: '\u0085' },
      { ...fields[0], label: '日本語'.repeat(30) },
      { ...fields[0], help: null },
      { ...fields[1], options: [options[0], options[0]] },
      { ...fields[1], options: Array.from({ length: 21 }, (_, i) => ({ value: `p${i}`, label: '選択' })) },
    ]) expect(() => open([question])).toThrow(ProtocolError);
    expect(() => open([fields[0], fields[0]])).toThrow(ProtocolError);
    const large = Array.from({ length: 12 }, (_, i) => ({
      ...fields[1],
      id: `long${i}`,
      options: Array.from({ length: 20 }, (_, option) => ({
        value: `opt${option}`, label: 'a'.repeat(256), code: '👩'.repeat(400),
      })),
      help: 'x\n'.repeat(512),
    }));
    expect(() => open(large)).toThrow(ProtocolError);
  });

  it('reads the larger form and validates choice preview data without changing answer limits', () => {
    const code = '📃'.repeat(50_000);
    const field = {
      ...fields[1], preview: 'side', thumb: 2000,
      options: [{ ...options[0], code, lang: 'diff', group: '提出案' }, options[1]],
    };
    expect(open([field]).form.questions[0]).toEqual(field);
    for (const invalid of [
      { ...field, thumb: 2001 }, { ...field, preview: 'popup' },
      { ...field, options: [{ ...field.options[0], code: code + 'x' }] },
      { ...field, options: [{ ...field.options[0], image: '/source.png' }] },
      { ...field, options: [{ ...field.options[0], code: null }] },
      { ...field, options: [{ ...field.options[0], lang: 'a'.repeat(41) }] },
    ]) expect(() => open([invalid])).toThrow(ProtocolError);
  });

  it('validates optional and required answers, never applying special object keys', () => {
    const pending = open();
    const answers = { say: '日本語\n\t回答', ['__proto__']: ['b', 'a'] };
    const result = questionResponse(pending, answers);
    expect(result).toEqual({ id: entry.id, run_id: origin.run_id, action: 'answer', answers: { ...answers, ['__proto__']: ['a', 'b'] } });
    if (result.action === 'answer') expect(Object.getPrototypeOf(result.answers)).toBeNull();
    expect(questionResponse(pending)).toEqual({ id: entry.id, run_id: origin.run_id, action: 'cancel' });
    for (const invalid of [
      { say: 'ok' },
      { ...answers, choose: 'unknown' },
      { ...answers, say: '\u00a0\t\n' },
      { ...answers, say: '\0' },
      { ...answers, say: '界'.repeat(683) },
      { ...answers, ['__proto__']: ['a', 'a'] },
      { ...answers, ['__proto__']: [] },
      { ...answers, unexpected: 'a' },
    ]) expect(() => questionResponse(pending, invalid)).toThrow(ProtocolError);
    expect(() => questionAccepted({ accepted: true })).not.toThrow();
    expect(() => questionAccepted({ accepted: false })).toThrow(ProtocolError);
  });

  it('omits a cleared optional text field but keeps actual text', () => {
    const pending = open([{ type: 'text', id: 'memo', label: '任意', required: false }]);
    expect(questionResponse(pending, { memo: '' })).toMatchObject({ action: 'answer', answers: {} });
    const cleared = questionResponse(pending, { memo: '' });
    expect(cleared.action === 'answer' && Object.keys(cleared.answers)).toEqual([]);
    expect(questionResponse(pending, { memo: ' 残す ' })).toMatchObject({
      action: 'answer',
      answers: { memo: ' 残す ' },
    });
  });

  it('rejects field answers when the combined escaped JSON body exceeds 48 KiB', () => {
    const questions = Array.from({ length: 12 }, (_, i) => ({ ...fields[0], id: `text${i}` }));
    const pending = open(questions);
    expect(() => questionResponse(pending, Object.fromEntries(questions.map(field => [field.id, 'x\n'.repeat(512)])))).not.toThrow();
    expect(() => questionResponse(pending, Object.fromEntries(questions.map(field => [field.id, `x${'\n'.repeat(2047)}`])))).toThrow(ProtocolError);
  });

  it('initializes edit, rank, and table defaults on the current form only', () => {
    const pending = open([
      { type: 'edit', id: 'draft', label: 'Draft', required: false, text: 'first', rows: 4, mono: false },
      { type: 'rank', id: 'priority', label: 'Priority', required: true, options, default: ['b', 'a'] },
      {
        type: 'table', id: 'plan', label: 'Plan', required: true, options, default: 'b',
        rows: [{ value: '__proto__', label: 'Row one', default: 'a' }, { value: 'rest', label: 'Row two' }],
        row_label: 'Work', pick_label: 'Pick',
      },
    ]);
    const draft = initialQuestionAnswers(pending.form);
    expect(draft).toEqual({ draft: 'first', priority: ['b', 'a'], plan: { ['__proto__']: 'a', rest: 'b' } });
    expect(Object.getPrototypeOf(draft.plan)).toBeNull();
    if (!Array.isArray(draft.priority)) throw new Error('expected order');
    draft.priority.reverse();
    draft.draft = '';
    const response = questionResponse(pending, draft);
    expect(response.action).toBe('answer');
    if (response.action !== 'answer') throw new Error('expected answers');
    expect(response.answers).toEqual({ ...draft, priority: ['a', 'b'] });
    expect(Object.getPrototypeOf(response.answers.plan)).toBeNull();
    expect(initialQuestionAnswers(pending.form).priority).toEqual(['b', 'a']);
    expect(initialQuestionAnswers()).toEqual({});
  });

  it('checks mixed field values, order, row identities and edit Unicode limits before sending', () => {
    const edit = { type: 'edit', id: 'draft', label: 'Draft', required: true, text: '📃'.repeat(10_000) };
    const rank = { type: 'rank', id: 'rank', label: 'Rank', required: true, options };
    const table = {
      type: 'table', id: 'table', label: 'Table', required: true, options,
      rows: [{ value: 'p', label: 'Row 1' }, { value: 'q', label: 'Row 2' }],
    };
    const pending = open([edit, rank, table, fields[0]]);
    const draft = initialQuestionAnswers(pending.form);
    expect(draft.table).toEqual({ p: 'a', q: 'a' });
    const answer = { ...draft, say: 'ok' };
    expect(() => questionResponse(pending, answer)).not.toThrow();
    const invalidAnswers: QuestionAnswers[] = [
      { ...answer, draft: '\u00a0' },
      { ...answer, draft: 'a'.repeat(10_001) },
      { ...answer, rank: ['b', 'b'] },
      { ...answer, rank: ['b', 'unknown'] },
      { ...answer, table: { p: 'b' } },
      { ...answer, table: { p: 'b', q: 'b', r: 'b' } },
      { ...answer, table: { p: 'b', q: 'unknown' } },
    ];
    for (const invalid of invalidAnswers) expect(() => questionResponse(pending, invalid)).toThrow(ProtocolError);
    expect(() => open([{ ...rank, default: ['a', 'a'] }])).toThrow(ProtocolError);
    expect(() => open([{ ...table, rows: [table.rows[0], table.rows[0]] }])).toThrow(ProtocolError);
    expect(() => open([{ ...table, default: 'unknown' }])).toThrow(ProtocolError);
  });
});
