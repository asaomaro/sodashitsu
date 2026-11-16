// stdout belongs exclusively to the SDK protocol; diagnostics use stderr.
import assert from 'node:assert/strict';
import { stdio, SdkError } from '@sodashitsu/extension-sdk';
const log = value => console.error(JSON.stringify(value));
let session;
try {
  session = await stdio();
  const hello = session.hello;
  if (process.env.SODA_EXTENSION_ID) assert.equal(hello.extension.id, process.env.SODA_EXTENSION_ID);
  if (process.env.SODA_EXTENSION_RUN_ID) assert.equal(hello.runId, process.env.SODA_EXTENSION_RUN_ID);
  assert.equal(process.env.SODACTL_TOKEN, undefined);
  assert.equal(process.env.SODA_PANE_ID, undefined);
  log({ event: 'ready', kind: 'node-sdk', pid: process.pid, run_id: hello.runId, root: hello.extension.root ?? null });
  const [features, panes, denied] = await Promise.all([
    session.call('ext.features'), session.call('ext.panes'),
    session.call('ext.approve').then(() => { throw Error('unexpected management access'); }, error => error),
  ]);
  assert.deepEqual(features.methods, hello.methods); assert(Array.isArray(panes));
  assert(denied instanceof SdkError); assert.equal(denied.kind, 'Business');
  assert.equal(denied.service.code, 'unsupported');
  log({ event: 'panes', panes }); log({ event: 'verified' });
  if (process.argv.includes('--close')) {
    assert.equal((await session.close()).mode, 'stdio-released');
    await assert.rejects(stdio(), error => error.kind === 'AlreadyClaimed');
    log({ event: 'closed', singleton: true });
  } else {
    for (;;) {
      const event = await session.nextEvent(); if (!event) break;
      if (event.type === 'ext.panes') log({ event: 'panes', panes: event.value.panes });
    }
    assert.equal((await session.closed()).mode, 'stdio-released');
  }
} catch {
  console.error('Node SDK observer failed'); process.exitCode = 1;
} finally {
  if (session) await session.close().catch(() => { process.exitCode = 1; });
}
