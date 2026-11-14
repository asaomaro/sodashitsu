import assert from 'node:assert/strict';
import { createInterface } from 'node:readline';
const input = createInterface({ input: process.stdin, crlfDelay: Infinity })[Symbol.asyncIterator]();
const read = async () => JSON.parse((await input.next()).value);
const hello = await read();
assert.equal(hello.type, 'ext.hello');
assert.equal(hello.v, 1);
assert.equal(hello.runId, process.env.SODA_EXTENSION_RUN_ID);
assert.equal(hello.extension.id, process.env.SODA_EXTENSION_ID);
assert.deepEqual(hello.methods, ['ext.features', 'ext.panes']);
assert.equal((await read()).type, 'ext.panes');
for (const [id, method] of [['features', 'ext.features'], ['panes', 'ext.panes'], ['unsupported', 'fixture.unsupported']]) {
  console.log(JSON.stringify({ id, method }));
  let response;
  do { response = await read(); } while (response.type === 'ext.panes');
  assert.equal(response.type, 'ext.result');
  assert.equal(response.id, id);
  if (id === 'features') assert.deepEqual(response.result.methods, hello.methods);
  else if (id === 'panes') assert.equal(response.result[0].id, '00000000-0000-4000-8000-000000000002');
  else assert.equal(response.error.code, 'unsupported');
}
console.error('controller peer verified');
while (!(await input.next()).done) {}
