import { describe, expect, it, vi } from 'vitest';
import { Client, type Environment } from '../src/client';

const connection = '11111111-1111-4111-8111-111111111111';
function clientWithResponse(response: Response): Client {
  const env = { fetch: vi.fn(async () => response), socket: () => { throw new Error('unexpected socket'); },
    sleep: async () => {} } as unknown as Environment;
  const client = new Client({ phase() {}, state() {}, status() {}, render: async () => false, notice() {} }, env);
  client.phase = 'ready';
  (client as unknown as { connection: string }).connection = connection;
  return client;
}

describe('terminal launch acknowledgement', () => {
  it('classifies a malformed successful response as an unknown outcome', async () => {
    const client = clientWithResponse(new Response('{', { status: 201, headers: { 'Content-Type': 'application/json' } }));
    await expect(client.launch({ kind: 'create_workspace' }, { policy: 'home' })).rejects.toMatchObject({ code: 'outcome_unknown' });
  });
  it('preserves a known rejection', async () => {
    const client = clientWithResponse(new Response('', { status: 403 }));
    await expect(client.launch({ kind: 'create_workspace' }, { policy: 'home' })).rejects.toMatchObject({ code: 'forbidden' });
  });
});
