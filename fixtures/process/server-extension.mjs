import { createInterface } from 'node:readline';
import assert from 'node:assert/strict';
let hello;
const replies = new Set();
const report = value => console.error(JSON.stringify(value));
for await (const line of createInterface({ input: process.stdin })) {
  const message = JSON.parse(line);
  if (!hello) {
    hello = message;
    assert.equal(hello.type, 'ext.hello');
    assert.equal(hello.v, 1);
    assert.equal(hello.runId, process.env.SODA_EXTENSION_RUN_ID);
    assert.equal(hello.extension.id, process.env.SODA_EXTENSION_ID);
    for (const method of ['ext.features', 'ext.panes', 'display.set', 'display.list', 'display.close', 'display.features']) assert(hello.methods.includes(method));
    assert(!hello.methods.includes('ext.approve'));
    assert.equal(process.env.SODACTL_TOKEN, undefined);
    assert.equal(process.env.SODA_PANE_ID, undefined);
    report({ event: 'ready', kind: 'javascript', pid: process.pid, run_id: hello.runId,
      url: process.env.SODA_SERVER_URL, cwd: process.cwd(), home: process.env.HOME });
    for (const [id, method] of [['features', 'ext.features'], ['panes', 'ext.panes'], ['unsupported', 'ext.approve']]) {
      console.log(JSON.stringify({ id, method }));
    }
  } else if (message.type === 'ext.panes') {
    report({ event: 'panes', panes: message.panes });
  } else {
    assert.equal(message.type, 'ext.result');
    if (message.id === 'features') {
      assert.deepEqual(message.result.methods, hello.methods);
      assert.deepEqual(message.result.display.features, hello.display.features);
      for (const format of ['panel', 'band', 'text', 'markdown', 'html']) assert(message.result.display.features.includes(format));
    } else if (message.id === 'panes') {
      assert.equal(message.ok, true);
      report({ event: 'panes', panes: message.result });
    } else {
      assert.equal(message.id, 'unsupported');
      assert.equal(message.error.code, 'unsupported');
    }
    replies.add(message.id);
    if (replies.size === 3) {
      if (process.argv.includes('--flood')) for (let i = 0; i < 300; i++) console.error(`flood-${i}`);
      report({ event: 'verified' });
    }
  }
}
