// Run as an approved extension. Use a registered app key, a relative instruction
// path under that app's project and a local receipt file. Optionally supply a
// query trigger and a status file for explicit lookups and additional instructions.
// Append --claude to request a Claude Code operator.
import { closeSync, openSync, readSync, renameSync, unlinkSync, writeFileSync } from 'node:fs';
import { isAbsolute } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { stdio, taskOperatorPrompt, taskOperatorPromptStatus, taskOperatorRequest, taskOperatorStatus } from '@sodashitsu/extension-sdk';

const args = process.argv.slice(2);
const engine = args.at(-1) === '--claude' ? 'claude' : 'codex';
if (engine === 'claude') args.pop();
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

async function fixtureCommand(text) {
  const {action, ...params} = JSON.parse(text);
  const call = action === 'request' ? taskOperatorRequest
    : action === 'prompt' ? taskOperatorPrompt
    : action === 'prompt_status' ? taskOperatorPromptStatus : null;
  if (call === null) throw new Error('Unknown fixture command');
  try { return await call(session, params); }
  catch (error) {
    if (error.service === undefined) throw error;
    return {error: error.service.code};
  }
}

async function reportStatus(requests) {
  while (!closing.signal.aborted) {
    try { await sleep(150, undefined, {signal: closing.signal}); }
    catch (error) { if (closing.signal.aborted) return; throw error; }
    let input;
    try { input = openSync(trigger, 'r'); }
    catch (error) { if (error.code === 'ENOENT') continue; throw error; }
    const bytes = Buffer.alloc(8193);
    let length;
    try { length = readSync(input, bytes); }
    finally { closeSync(input); }
    unlinkSync(trigger);
    if (length > 8192) throw new Error('Command file exceeds limit');
    const selected = bytes.toString('utf8', 0, length);
    if (selected.startsWith('{')) {
      publish(status, [await fixtureCommand(selected)]);
      continue;
    }
    const queries = length === 0 ? requests : [{request_id: selected}];
    const rows = [];
    for (const reference of queries) {
      try { rows.push(await taskOperatorStatus(session, reference)); }
      catch (error) {
        if (error.service?.code !== 'task_not_found') throw error;
        rows.push({request_id: reference.request_id, error: 'task_not_found'});
      }
    }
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
      pane_id: pane.id, instance_id: pane.content.binding.id, kind: engine, task_file,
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
