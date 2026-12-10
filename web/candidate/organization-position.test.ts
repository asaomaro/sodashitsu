import { expect, it } from 'vitest';
import { document } from '../src/protocol';
import { domain } from '../tests/fixtures';
import { projectSession } from './native-projection';

it('validates the saved ungrouped position and projects the same sidebar order', () => {
  const first = '66666666-6666-4666-8666-666666666666';
  const second = '77777777-7777-4777-8777-777777777777';
  const value = domain();
  value.snapshot.groups = [first, second].map(id => ({ id, label: id, collapsed: false }));
  const facts = { host: null, serverVersion: null, scrollbackLines: null, statuses: new Map(), frames: new Map() };
  for (const [anchor, expected] of [
    [undefined, [`g:${first}`, `g:${second}`, 'u']],
    [null, [`g:${first}`, `g:${second}`, 'u']],
    [second, [`g:${first}`, 'u', `g:${second}`]],
    [first, ['u', `g:${first}`, `g:${second}`]],
  ] as const) {
    const current = document({ ...value, ...(anchor === undefined ? {} : { ungrouped_before_group_id: anchor }) });
    expect(projectSession(current, facts).layout?.top).toEqual(expected);
  }
  expect(() => document({ ...value, ungrouped_before_group_id: '88888888-8888-4888-8888-888888888888' })).toThrow();
  expect(() => document({ ...value, ungrouped_before_group_id: 1 })).toThrow();
});
