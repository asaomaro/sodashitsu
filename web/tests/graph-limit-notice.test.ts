import { afterEach, expect, it, vi } from 'vitest';
import { GraphLimitDisplay, type GraphLimitNoticeRow } from '../src/graph-limit-notice';
import { C, P, R, T, W } from './fixtures';

afterEach(() => vi.useRealTimers());

it('keeps the newest three in arrival order and expires each at its original deadline', () => {
  vi.useFakeTimers();
  let rows: readonly GraphLimitNoticeRow[] = [];
  const display = new GraphLimitDisplay(latest => { rows = latest; });
  const limits = () => rows.map(row => row.limit);
  for (const [offset, limit] of [1, 2, 3, 4].entries()) {
    if (offset) vi.advanceTimersByTime(500);
    display.receive(C, { link: P, limit });
  }
  expect(limits()).toEqual([2, 3, 4]);
  expect(new Set(rows.map(row => row.id)).size).toBe(3);
  expect(vi.getTimerCount()).toBe(3);

  vi.advanceTimersByTime(2999);
  expect(limits()).toEqual([2, 3, 4]);
  vi.advanceTimersByTime(1);
  expect(limits()).toEqual([3, 4]);
  vi.advanceTimersByTime(500);
  expect(limits()).toEqual([4]);
  vi.advanceTimersByTime(500);
  expect(limits()).toEqual([]);
  expect(vi.getTimerCount()).toBe(0);
});

it('clears only the current physical owner and cancels the retired timers', () => {
  vi.useFakeTimers();
  let rows: readonly GraphLimitNoticeRow[] = [];
  const display = new GraphLimitDisplay(latest => { rows = latest; });
  display.receive(C, { link: P, limit: 1 });
  vi.advanceTimersByTime(1000);
  display.receive(W, { link: T, limit: 100 });
  display.retire(C);
  expect(rows).toEqual([{ link: T, limit: 100, id: 2 }]);
  expect(vi.getTimerCount()).toBe(1);

  vi.advanceTimersByTime(2999);
  expect(rows).toHaveLength(1);
  vi.advanceTimersByTime(1);
  expect(rows).toHaveLength(1);
  display.retire(W);
  expect(rows).toEqual([]);
  expect(vi.getTimerCount()).toBe(0);
  display.receive(C, { link: R, limit: 2 });
  display.clear();
  vi.advanceTimersByTime(5000);
  expect(rows).toEqual([]);
  expect(vi.getTimerCount()).toBe(0);
});
