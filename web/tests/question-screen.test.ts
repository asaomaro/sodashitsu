import { describe, expect, it, vi } from 'vitest';
import { OperationError } from '../src/client';
import { QuestionScreen, type QuestionPort, type QuestionView } from '../src/question-screen';
import type { PendingQuestion, QuestionSummary } from '../src/pane-questions';
import { C, P, R, T, W } from './fixtures';
const Q = T;

const first = { id: P, origin: { workspace_id: W, tab_id: C, pane_id: P, run_id: R,
  workspace_label: '作業場', tab_label: '提案', pane_label: null } };
const second = { id: Q, origin: { ...first.origin, pane_id: Q } };
function pending(question: QuestionSummary): PendingQuestion {
  return { question, form: { title: '確認', questions: [{ id: 'notes', label: '回答', type: 'text', required: true }] } };
}
function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((yes, no) => { resolve = yes; reject = no; });
  return { resolve, reject, promise };
}
const flush = async () => { for (let i = 0; i < 16; i++) await Promise.resolve(); };

function fixture() {
  const port = {
    subscribeQuestions: vi.fn<QuestionPort['subscribeQuestions']>().mockResolvedValue([first, second]),
    listQuestions: vi.fn<QuestionPort['listQuestions']>().mockResolvedValue([first, second]),
    readQuestion: vi.fn<QuestionPort['readQuestion']>().mockImplementation(async row => pending(row)),
    respondQuestion: vi.fn<QuestionPort['respondQuestion']>().mockResolvedValue(),
  };
  let last!: QuestionView;
  const screen = new QuestionScreen(port, view => { last = view; });
  return { port, screen, get view() { return last; } };
}

describe('question screen ownership', () => {
  it('registers only once and consumes a notification received before registration', async () => {
    const f = fixture(), subscribed = deferred<QuestionSummary[]>();
    f.port.subscribeQuestions.mockReturnValueOnce(subscribed.promise);
    f.port.listQuestions.mockResolvedValueOnce([second]);
    f.screen.start();
    f.screen.start();
    f.screen.changed();
    expect(f.port.subscribeQuestions).toHaveBeenCalledTimes(1);
    expect(f.port.listQuestions).not.toHaveBeenCalled();
    subscribed.resolve([first]);
    await flush();
    expect(f.view.rows).toEqual([second]);
    expect(f.port.listQuestions).toHaveBeenCalledTimes(1);
    expect(f.port.readQuestion).not.toHaveBeenCalled();
  });

  it('coalesces change hints and handles a newer hint after a failed list read', async () => {
    const f = fixture(), result = deferred<QuestionSummary[]>();
    f.port.listQuestions.mockReturnValueOnce(result.promise).mockResolvedValueOnce([second]);
    f.screen.start();
    await flush();
    f.screen.changed();
    f.screen.changed();
    f.screen.changed();
    expect(f.port.listQuestions).toHaveBeenCalledTimes(1);
    result.reject(new OperationError('capacity'));
    await flush();
    expect(f.port.listQuestions).toHaveBeenCalledTimes(2);
    expect(f.view.rows).toEqual([second]);
  });

  it('keeps one outstanding body and ignores the slow body of a previous selection', async () => {
    const f = fixture(), result = deferred<PendingQuestion>();
    f.port.readQuestion.mockReturnValueOnce(result.promise);
    f.screen.start();
    await flush();
    expect(f.screen.suggestion).toBe(P);
    f.screen.open(P);
    f.screen.open(Q);
    expect(f.port.readQuestion).toHaveBeenCalledTimes(1);
    result.resolve(pending(first));
    await flush();
    expect(f.view.form?.question.id).toBe(Q);
    f.screen.close();
    expect(f.view.selected).toBeNull();
    expect(f.screen.suggestion).toBe(P);
    expect(f.port.respondQuestion).not.toHaveBeenCalled();
    f.screen.open(Q);
    await flush();
    expect(f.view.form?.question.id).toBe(Q);
  });

  it('clears disconnected generations and never repeats a pending write', async () => {
    const f = fixture(), result = deferred<void>();
    f.port.respondQuestion.mockReturnValueOnce(result.promise);
    f.screen.start();
    await flush();
    f.screen.open(P);
    await flush();
    const original = f.view.form!;
    const write = f.screen.respond(original, { notes: 'Japan' });
    await f.screen.respond(original, { notes: 'Duplicate' });
    expect(f.view.busy).toBe(true);
    f.screen.reset();
    f.screen.start();
    await flush();
    f.screen.open(P);
    await flush();
    const afterReconnect = f.view.form!;
    result.resolve();
    await write;
    expect(f.view.form).toBe(afterReconnect);
    expect(f.port.respondQuestion).toHaveBeenCalledTimes(1);
    await f.screen.respond(original);
    expect(f.port.respondQuestion).toHaveBeenCalledTimes(1);
  });

  it('drops closed questions and retains the active input on a validation error', async () => {
    const f = fixture();
    f.port.respondQuestion.mockRejectedValueOnce(new OperationError('invalid_request'));
    f.screen.start();
    await flush();
    f.screen.open(P);
    await flush();
    const active = f.view.form!;
    await f.screen.respond(active, { notes: 'invalid' });
    expect(f.view.form).toBe(active);
    expect(f.view.feedback).toBe('invalid_request');
    f.port.listQuestions.mockResolvedValueOnce([second]);
    f.screen.changed();
    await flush();
    expect(f.view.form).toBeNull();
    expect(f.view.feedback).toBe('question_closed');
    expect(f.screen.suggestion).toBe(Q);
    f.screen.open(Q);
    await flush();
    await f.screen.respond(f.view.form!);
    expect(f.port.respondQuestion.mock.calls.at(-1)?.[1]).toBeUndefined();
    expect(f.view.feedback).toBe('question_cancelled');
  });
});
