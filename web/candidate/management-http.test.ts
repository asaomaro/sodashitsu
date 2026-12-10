import { expect, it, vi } from 'vitest';
import { Client, type Environment } from '../src/client';

it('accepts a matching close reply when the close itself changed the displayed document', async () => {
  let respond!: (value: Response) => void;
  const fetch = vi.fn(() => new Promise<Response>(resolve => { respond = resolve; }));
  const client = new Client({ phase() {}, state() {}, status() {}, render: async () => false, notice() {} },
    { fetch, socket: () => { throw new Error('unexpected'); }, sleep: async () => {} } as unknown as Environment);
  let beforeStillCurrent = true;
  const connection = { id: '11111111-1111-4111-8111-111111111111', current: () => true };
  const request = client.managementHttp('workspace', { focus: {}, action: { op: 'close' } }, connection, () => beforeStillCurrent, true);
  beforeStillCurrent = false;
  respond(new Response(JSON.stringify({ status: 'ok', result: { op: 'closed', was_focused: true, focus: null } }),
    { status: 200, headers: { 'Content-Type': 'application/json' } }));
  await expect(request).resolves.toEqual({ op: 'closed', was_focused: true, focus: null });
});
