import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as fs from 'node:fs/promises';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { checkOutputBoundary } from './output_boundary.mjs';

test('output isolation rejects the checkout and symlink ancestors without writes', async () => {
  const root = await fs.mkdtemp(join(tmpdir(), 'soda-perf-boundary-'));
  try {
    const reference = join(root, 'reference');
    await fs.mkdir(reference);
    const alias = join(root, 'alias');
    await fs.symlink(reference, alias);
    for (const base of [reference, alias]) {
      await assert.rejects(checkOutputBoundary(reference, base));
      await assert.rejects(checkOutputBoundary(reference, join(base, 'new', 'child.mjs')));
    }
    await checkOutputBoundary(reference, join(root, 'outside', 'child.mjs'));
    assert.deepEqual(await fs.readdir(reference), []);
    assert.deepEqual((await fs.readdir(root)).sort(), ['alias', 'reference']);
  } finally { await fs.rm(root, { recursive: true, force: true }); }
});

test('performance generator rejects unsafe, existing and colliding outputs before loading sources', async () => {
  const root = await fs.mkdtemp(join(tmpdir(), 'soda-perf-cli-'));
  try {
    const reference = join(root, 'reference');
    await fs.mkdir(reference);
    const child = join(root, 'child.mjs');
    await fs.writeFile(child, 'preserve');
    const run = (out, manifest) => spawnSync(process.execPath, [
      fileURLToPath(new URL('./reference_engine.mjs', import.meta.url)), reference, out, manifest,
    ], { encoding: 'utf8' });
    const unsafe = run(join(reference, 'new', 'child.mjs'), join(root, 'manifest.json'));
    assert.notEqual(unsafe.status, 0);
    assert.match(unsafe.stderr, /outside reference/);
    const existing = run(child, join(root, 'manifest.json'));
    assert.notEqual(existing.status, 0);
    assert.match(existing.stderr, /output already exists/);
    assert.notEqual(run(child, child).status, 0);
    assert.equal(await fs.readFile(child, 'utf8'), 'preserve');
    assert.deepEqual(await fs.readdir(reference), []);
    assert.deepEqual((await fs.readdir(root)).sort(), ['child.mjs', 'reference']);
  } finally { await fs.rm(root, { recursive: true, force: true }); }
});
