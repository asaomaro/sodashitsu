import assert from 'node:assert/strict';
import { setImmediate as turn } from 'node:timers/promises';
import { Worker } from 'node:worker_threads';
import { fstatSync } from 'node:fs';
import { stdio } from '../../src/index.mjs';

const mode = process.argv[2], log = value => console.error(JSON.stringify(value));
const kind = name => error => error.kind === name;
if (mode === 'worker') {
  const source = `import {stdio} from ${JSON.stringify(new URL('../../src/index.mjs', import.meta.url).href)}; await stdio().then(()=>{throw Error('unexpected')},error=>{if(error.kind!=='Unsupported')throw error});`;
  const worker = new Worker(new URL(`data:text/javascript,${encodeURIComponent(source)}`));
  await new Promise((resolve, reject) => { worker.on('error', reject); worker.on('exit', code => code ? reject(Error('worker failed')) : resolve()); });
  log({ event: 'worker-unsupported' });
} else if (mode === 'unsupported') {
  await assert.rejects(stdio(), kind('Unsupported')); log({ event: 'unsupported' });
} else {
  if (mode === 'close') await assert.rejects(stdio({helloTimeoutMs:0}), kind('InvalidInput'));
  if (mode === 'retry') {
    await assert.rejects(stdio({helloTimeoutMs:30}), kind('TimedOutBeforeSend'));
    await assert.rejects(stdio(), kind('AlreadyClaimed'));
    await turn(); await turn(); log({ event: 'retry-ready' });
  }
  const before = { readable: process.stdin.listenerCount('readable'), errorIn: process.stdin.listenerCount('error'), errorOut: process.stdout.listenerCount('error') };
  const opening = stdio();
  await assert.rejects(stdio(), kind('AlreadyClaimed'));
  const session = await opening;
  const duplicate = await import('../../src/stdio.mjs?duplicate=1');
  await assert.rejects(duplicate.stdio(), kind('AlreadyClaimed'));
  if (mode === 'broken') {
    const outcome = session.call('broken', {data:'x'.repeat(2*1024*1024)}).catch(error => error.kind);
    assert.equal((await session.closed()).reason, 'Transport');
    assert.equal(await outcome, 'OutcomeUnknown');
  } else if (mode === 'slow') {
    const outcome = session.call('block', {data:'x'.repeat(2*1024*1024)}).catch(error => error.kind);
    await turn(); await turn();
    const close = session.close(); assert.equal(close, session.close());
    await assert.rejects(close, kind('ShutdownIncomplete'));
    assert.equal(await outcome, 'OutcomeUnknown');
    await assert.rejects(duplicate.stdio(), kind('AlreadyClaimed'));
    log({ event: 'incomplete' });
    const report = await session.closed(); assert.equal(report.unresolved, 1);
  } else if (mode === 'eof') {
    while (await session.nextEvent()) {}
    assert.equal((await session.closed()).reason, 'Eof');
  } else {
    assert.equal((await session.close()).mode, 'stdio-released');
  }
  assert.equal(process.stdin.listenerCount('readable'), before.readable);
  assert.equal(process.stdin.listenerCount('error'), before.errorIn);
  assert.equal(process.stdout.listenerCount('error'), before.errorOut);
  fstatSync(0); fstatSync(1); // release has not closed either process descriptor.
  await assert.rejects(stdio(), kind('AlreadyClaimed'));
  log({ event: 'released', mode });
}
