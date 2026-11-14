import { readFile } from 'node:fs/promises';
import { createInterface } from 'node:readline';
import assert from 'node:assert/strict';
const data = JSON.parse(await readFile(new URL('../extensions/json-values.json', import.meta.url), 'utf8'));
const input = createInterface({ input: process.stdin, crlfDelay: Infinity })[Symbol.asyncIterator]();
console.log(JSON.stringify({ ready: 'json-boundary', leaderPid: process.pid }));
console.error('fixture diagnostic');
assert.equal((await input.next()).value, 'go');
for (const peer of data.peers) {
  console.log(peer.request);
  if (peer.expected !== null) assert.equal((await input.next()).value, peer.expected);
}
console.log('{"method":"compat.done"}');
assert.equal((await input.next()).done, true);
