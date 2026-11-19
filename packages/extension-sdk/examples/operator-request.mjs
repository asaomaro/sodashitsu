// Run as an approved extension. Use a registered app key, a relative instruction
// path under that app's project and a local receipt file.
import { renameSync, writeFileSync } from 'node:fs';
import { isAbsolute } from 'node:path';
import { stdio, taskOperatorRequest, taskOperatorStatus } from '@sodashitsu/extension-sdk';

const [key, task_file, receipt] = process.argv.slice(2);
if (!key || !task_file || !receipt || !isAbsolute(receipt)) throw new Error('Invalid example arguments');
const session = await stdio();
try {
  const panes = await session.call('ext.panes');
  if (!Array.isArray(panes) || panes.length > 64) throw new Error('Invalid pane list');
  const results = [];
  for (const pane of panes) {
    if (pane.content?.kind !== 'app' || pane.content.binding?.extension_key !== key) continue;
    const request = await taskOperatorRequest(session, {
      pane_id: pane.id, instance_id: pane.content.binding.id, kind: 'codex', task_file,
    });
    results.push(await taskOperatorStatus(session, {request_id: request.request_id}));
  }
  const temporary = receipt + '.pending';
  writeFileSync(temporary, JSON.stringify(results), {mode: 0o600});
  renameSync(temporary, receipt);
  while (await session.nextEvent()) {
    // Keep the current extension alive until the owner closes its transport.
  }
} finally {
  await session.close();
}
