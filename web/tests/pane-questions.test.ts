import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
import { ProtocolError } from '../src/protocol';
import { initialQuestionAnswers, questionAccepted, questionChanged, questionList, questionMediaChunk, questionRead, questionResponse, visibleQuestions, type QuestionAnswers } from '../src/pane-questions';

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
        id: entry.id, run_id: origin.run_id, action: 'answer', answers: item.answers,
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
    expect(result).toEqual({ id: entry.id, run_id: origin.run_id, action: 'answer', answers });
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
