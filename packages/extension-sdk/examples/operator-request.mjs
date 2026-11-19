// Run as an approved extension. Use a registered app key, a relative instruction
// path under that app's project and a local receipt file. Optionally supply a
// query trigger and a status file to read the same requests again on demand.
import { renameSync, unlinkSync, writeFileSync } from 'node:fs';
import { isAbsolute } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { stdio, taskOperatorRequest, taskOperatorStatus } from '@sodashitsu/extension-sdk';

const args = process.argv.slice(2);
const [key, task_file, receipt, trigger, status] = args;
if (![3, 5].includes(args.length) || !key || !task_file || !isAbsolute(receipt) ||
    (trigger !== undefined && (!isAbsolute(trigger) || !isAbsolute(status)))) throw new Error('Invalid example arguments');

function publish(path, rows) {
  const temporary = path + '.pending';
  writeFileSync(temporary, JSON.stringify(rows), {mode: 0o600});
  renameSync(temporary, path);
}

const session = await stdio();
const closing = new AbortController();

async function consumeEvents() {
  while (await session.nextEvent()) {
    // Keep the current extension alive until the owner closes its transport.
  }
}

async function reportStatus(requests) {
  while (!closing.signal.aborted) {
    try { await sleep(150, undefined, {signal: closing.signal}); }
    catch (error) { if (closing.signal.aborted) return; throw error; }
    try { unlinkSync(trigger); }
    catch (error) { if (error.code === 'ENOENT') continue; throw error; }
    const rows = [];
    for (const reference of requests) rows.push(await taskOperatorStatus(session, reference));
    publish(status, rows);
  }
}

try {
  const panes = await session.call('ext.panes');
  if (!Array.isArray(panes) || panes.length > 64) throw new Error('Invalid pane list');
  const results = [];
  const references = [];
  for (const pane of panes) {
    if (pane.content?.kind !== 'app' || pane.content.binding?.extension_key !== key) continue;
    const request = await taskOperatorRequest(session, {
      pane_id: pane.id, instance_id: pane.content.binding.id, kind: 'codex', task_file,
    });
    const reference = {request_id: request.request_id};
    results.push(await taskOperatorStatus(session, reference));
    references.push(reference);
  }
  publish(receipt, results);
  if (trigger === undefined) await consumeEvents();
  else await Promise.race([consumeEvents(), reportStatus(references)]);
} finally {
  closing.abort();
  await session.close();
}
