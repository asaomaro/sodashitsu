import { describe, expect, it } from 'vitest';
import { ProtocolError } from '../src/protocol';
import { questionAccepted, questionChanged, questionList, questionRead, questionResponse } from '../src/pane-questions';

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
      { ...fields[0], type: 'edit' },
      { ...fields[0], options: [] },
      { ...fields[0], html: '<b>content</b>' },
      { ...fields[0], label: '\u0085' },
      { ...fields[0], label: '日本語'.repeat(30) },
      { ...fields[0], help: null },
      { ...fields[1], options: [options[0], options[0]] },
      { ...fields[1], options: Array.from({ length: 21 }, (_, i) => ({ value: `p${i}`, label: '選択' })) },
    ]) expect(() => open([question])).toThrow(ProtocolError);
    expect(() => open([fields[0], fields[0]])).toThrow(ProtocolError);
    const large = Array.from({ length: 12 }, (_, i) => ({ ...fields[1], id: `long${i}`, options: [
      { value: 'one', label: 'a'.repeat(256) },
      { value: 'two', label: 'a'.repeat(256) },
      { value: 'three', label: 'a'.repeat(256) },
      { value: 'four', label: 'a'.repeat(256) },
      { value: 'five', label: 'a'.repeat(256) },
    ], help: 'x\n'.repeat(512) }));
    expect(() => open(large)).toThrow(ProtocolError);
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

  it('rejects otherwise valid field answers when the combined JSON body exceeds 8 KiB', () => {
    const questions = Array.from({ length: 4 }, (_, i) => ({ ...fields[0], id: `text${i}` }));
    const pending = open(questions);
    expect(() => questionResponse(pending, Object.fromEntries(questions.map(field => [field.id, 'x\n'.repeat(512)])))).not.toThrow();
    expect(() => questionResponse(pending, Object.fromEntries(questions.map(field => [field.id, 'x\n'.repeat(1024)])))).toThrow(ProtocolError);
  });
});
