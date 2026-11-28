import { spawn } from 'node:child_process';
import { open, readFile, stat } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { createInterface } from 'node:readline';
import { expect, test } from '@playwright/test';
import { binary, input, output, root } from './harness';

interface Fixture {
  url: string;
  token: string;
  machine: string;
  workspace: string;
  aPane: string;
  bPane: string;
  aDirectory: string;
  bDirectory: string;
}

interface Packet {
  id?: number; method?: string;
  params?: { data_base64?: string };
  result?: { path?: string }; error?: {code?: string};
}
test('files reach the selected SSH run in order with exact bytes', async ({ page }) => {
  test.setTimeout(65_000);
  const child = spawn('/usr/bin/python3', [join(root, 'scripts/machine_question_fixture.py'), binary], {
    cwd: root,
    env: { PATH: '/usr/bin:/bin', LANG: 'C.UTF-8', SODA_TEST_PYTHONPATH: process.env.SODA_TEST_PYTHONPATH ?? '', SODA_TEST_TCP_NODELAY: process.env.SODA_TEST_TCP_NODELAY ?? '' },
    stdio: ['pipe', 'pipe', 'pipe'],
  });
  child.stdin.on('error', () => {});
  let diagnostic = '';
  child.stderr.on('data', chunk => { diagnostic = (diagnostic + String(chunk)).slice(-8192); });
  const lines = createInterface({ input: child.stdout });
  const exited = new Promise<number | null>(resolve => {
    child.once('exit', resolve);
    child.once('error', () => resolve(null));
  });
  let failed = false;
  try {
    const fixture = await new Promise<Fixture>((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('private A/B image fixture was not ready')), 30_000);
      lines.once('line', line => {
        clearTimeout(timer);
        try { resolve(JSON.parse(line) as Fixture); }
        catch { reject(new Error('invalid private fixture readiness')); }
      });
      void exited.then(() => {
        clearTimeout(timer);
        reject(new Error('private A/B image fixture exited before readiness'));
      });
    });
    const browserAsset = await fetch(fixture.url + '/assets/app.js', { signal: AbortSignal.timeout(8000) });
    expect(browserAsset.ok).toBe(true);
    expect(Buffer.from(await browserAsset.arrayBuffer()).equals(await readFile(join(root, 'web/dist/assets/app.js')))).toBe(true);
    const sent: Packet[] = [], received: Packet[] = [];
    let localPosts = 0;
    page.on('request', request => { if (new URL(request.url()).pathname.endsWith('/dropped-file')) localPosts++; });
    await page.routeWebSocket(url => url.pathname.includes('/api/v1/machine-channels/'), route => {
      const server = route.connectToServer();
      route.onMessage(message => {
        if (typeof message === 'string') sent.push(JSON.parse(message) as Packet);
        server.send(message);
      });
      server.onMessage(message => {
        if (typeof message === 'string') received.push(JSON.parse(message) as Packet);
        route.send(message);
      });
    });
    await page.goto(fixture.url);
    await page.getByLabel('ログイントークン').fill(fixture.token);
    await page.getByRole('button', { name: 'ログイン', exact: true }).click();
    await expect(page.locator(`.pane-surface[data-pane-id="${fixture.aPane}"]`)).toBeVisible();
    const picker = page.getByRole('dialog', { name: '接続先を切り替える' });
    const machines = picker.getByLabel('接続先', { exact: true });
    const workspaces = picker.getByLabel('ワークスペース', { exact: true });
    async function selectB() {
      const first = sent.length;
      await page.locator('[data-machine-picker]').click();
      await expect(machines.locator('option', { hasText: 'private native B' })).toBeEnabled();
      await machines.selectOption(fixture.machine);
      await expect(workspaces.locator(`option[value="${fixture.workspace}"]`)).toHaveCount(1);
      await workspaces.selectOption(fixture.workspace);
      await picker.getByRole('button', { name: '切り替える', exact: true }).click();
      await expect(page.locator(`.pane-surface[data-pane-id="${fixture.bPane}"]`)).toBeVisible();
      await expect(input(page)).toBeEnabled();
      await expect.poll(() => sent.slice(first).some(packet => packet.method === 'pane_ack')).toBe(true);
      await input(page).focus();
    }
    const remoteInput = (from: number) => sent.slice(from).flatMap(packet =>
      packet.method === 'pane_input' && packet.params?.data_base64
        ? [Buffer.from(packet.params.data_base64, 'base64url')] : []);
    await selectB();
    await input(page).pressSequentially("stty -echo; printf 'FILE_%s\\n' 'READY'; cat", { delay: 5 });
    await input(page).press('Enter');
    await expect(output(page)).toContainText('FILE_READY');
    const from = sent.length;
    await page.locator('.pane-surface[data-active=true] .terminal-host').evaluate(el => {
      const data = new DataTransfer();
      data.items.add(new File([new Uint8Array([0, 13, 200, 255])], "報告 ' copy.bin"));
      data.items.add(new File([], 'empty.txt', {type: 'text/plain'}));
      data.items.add(new File(['second'], "報告 ' copy.bin"));
      el.dispatchEvent(new DragEvent('drop', {dataTransfer:data, bubbles:true, cancelable:true}));
    });
    await input(page).pressSequentially('AFTER');
    await expect.poll(() => received.filter(p => p.result?.path).length).toBe(3);
    const paths = received.flatMap(p => p.result?.path ? [p.result.path] : []);
    const quote = (path: string) => "'" + path.replaceAll("'", "'\\''") + "' ";
    await expect.poll(() => Buffer.concat(remoteInput(from)).toString()).toBe(paths.map(quote).join('') + 'AFTER');
    expect(new Set(paths).size).toBe(3);
    expect(paths.every(p => p.startsWith(join(dirname(fixture.bDirectory), 'B', 'dropped-files') + '/'))).toBe(true);
    expect(await readFile(paths[0]!)).toEqual(Buffer.from([0, 13, 200, 255]));
    expect(await readFile(paths[1]!)).toEqual(Buffer.alloc(0));
    expect(await readFile(paths[2]!)).toEqual(Buffer.from('second'));
    expect(localPosts).toBe(0);
    expect(Buffer.concat(remoteInput(from)).toString()).not.toContain('\r');
  } catch (error) {
    failed = true;
    if (diagnostic) test.info().annotations.push({ type: 'private fixture', description: diagnostic });
    throw error;
  } finally {
    lines.close();
    child.stdin.end(JSON.stringify({ action: 'stop' }) + '\n');
    const kill = setTimeout(() => child.kill('SIGTERM'), 12_000);
    try {
      const exit = await exited;
      if (!failed) expect(exit).toBe(0);
    } finally { clearTimeout(kill); }
  }
});

test('an invalid SSH commit result pastes only the confirmed prefix without retry', async ({ page }) => {
  test.setTimeout(65_000);
  const child = spawn('/usr/bin/python3', [join(root, 'scripts/machine_question_fixture.py'), binary], {
    cwd: root,
    env: { PATH: '/usr/bin:/bin', LANG: 'C.UTF-8', SODA_TEST_PYTHONPATH: process.env.SODA_TEST_PYTHONPATH ?? '', SODA_TEST_TCP_NODELAY: process.env.SODA_TEST_TCP_NODELAY ?? '' },
    stdio: ['pipe', 'pipe', 'pipe'],
  });
  child.stdin.on('error', () => {});
  let diagnostic = '';
  child.stderr.on('data', chunk => { diagnostic = (diagnostic + String(chunk)).slice(-8192); });
  const lines = createInterface({ input: child.stdout });
  const exited = new Promise<number | null>(resolve => {
    child.once('exit', resolve);
    child.once('error', () => resolve(null));
  });
  let failed = false;
  try {
    const fixture = await new Promise<Fixture>((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('private A/B image fixture was not ready')), 30_000);
      lines.once('line', line => {
        clearTimeout(timer);
        try { resolve(JSON.parse(line) as Fixture); }
        catch { reject(new Error('invalid private fixture readiness')); }
      });
      void exited.then(() => {
        clearTimeout(timer);
        reject(new Error('private A/B image fixture exited before readiness'));
      });
    });
    const browserAsset = await fetch(fixture.url + '/assets/app.js', { signal: AbortSignal.timeout(8000) });
    expect(browserAsset.ok).toBe(true);
    expect(Buffer.from(await browserAsset.arrayBuffer()).equals(await readFile(join(root, 'web/dist/assets/app.js')))).toBe(true);
    const sent: Packet[] = [], received: Packet[] = [];
    let localPosts = 0, commits = 0, lostId: number | undefined;
    page.on('request', request => { if (new URL(request.url()).pathname.endsWith('/dropped-file')) localPosts++; });
    await page.routeWebSocket(url => url.pathname.includes('/api/v1/machine-channels/'), route => {
      const server = route.connectToServer();
      route.onMessage(message => {
        if (typeof message === 'string') { const packet = JSON.parse(message) as Packet; sent.push(packet); if (packet.method === 'dropped_file_commit' && ++commits === 2) lostId = packet.id; }
        server.send(message);
      });
      server.onMessage(message => {
        if (typeof message === 'string') { const packet = JSON.parse(message) as Packet; received.push(packet); if (lostId !== undefined && packet.id === lostId) { route.send(JSON.stringify({id:packet.id,result:{lost:true}})); return; } }
        route.send(message);
      });
    });
    await page.goto(fixture.url);
    await page.getByLabel('ログイントークン').fill(fixture.token);
    await page.getByRole('button', { name: 'ログイン', exact: true }).click();
    await expect(page.locator(`.pane-surface[data-pane-id="${fixture.aPane}"]`)).toBeVisible();
    const picker = page.getByRole('dialog', { name: '接続先を切り替える' });
    const machines = picker.getByLabel('接続先', { exact: true });
    const workspaces = picker.getByLabel('ワークスペース', { exact: true });
    async function selectB() {
      const first = sent.length;
      await page.locator('[data-machine-picker]').click();
      await expect(machines.locator('option', { hasText: 'private native B' })).toBeEnabled();
      await machines.selectOption(fixture.machine);
      await expect(workspaces.locator(`option[value="${fixture.workspace}"]`)).toHaveCount(1);
      await workspaces.selectOption(fixture.workspace);
      await picker.getByRole('button', { name: '切り替える', exact: true }).click();
      await expect(page.locator(`.pane-surface[data-pane-id="${fixture.bPane}"]`)).toBeVisible();
      await expect(input(page)).toBeEnabled();
      await expect.poll(() => sent.slice(first).some(packet => packet.method === 'pane_ack')).toBe(true);
      await input(page).focus();
    }
    const remoteInput = (from: number) => sent.slice(from).flatMap(packet =>
      packet.method === 'pane_input' && packet.params?.data_base64
        ? [Buffer.from(packet.params.data_base64, 'base64url')] : []);
    await selectB();
    await input(page).pressSequentially("stty -echo; printf 'FILE_%s\\n' 'READY'; cat", { delay: 5 });
    await input(page).press('Enter');
    await expect(output(page)).toContainText('FILE_READY');
    const from = sent.length;
    await page.locator('.pane-surface[data-active=true] .terminal-host').evaluate(el => {
      const data = new DataTransfer();
      data.items.add(new File([new Uint8Array([0, 13, 200, 255])], "報告 ' copy.bin"));
      data.items.add(new File([], 'empty.txt', {type: 'text/plain'}));
      data.items.add(new File(['second'], "報告 ' copy.bin"));
      el.dispatchEvent(new DragEvent('drop', {dataTransfer:data, bubbles:true, cancelable:true}));
    });
    await input(page).pressSequentially('AFTER');
    await expect.poll(() => received.filter(p => p.result?.path).length).toBe(2);
    const paths = received.flatMap(p => p.result?.path ? [p.result.path] : []);
    const quote = (path: string) => "'" + path.replaceAll("'", "'\\''") + "' ";
    await expect.poll(() => Buffer.concat(remoteInput(from)).toString()).toBe(quote(paths[0]!) + 'AFTER');
    await expect(page.getByRole('alert')).toBeVisible();
    expect(await readFile(paths[0]!)).toEqual(Buffer.from([0, 13, 200, 255]));
    expect(await readFile(paths[1]!)).toEqual(Buffer.alloc(0));
    expect(commits).toBe(2);
    expect(localPosts).toBe(0);
  } catch (error) {
    failed = true;
    if (diagnostic) test.info().annotations.push({ type: 'private fixture', description: diagnostic });
    throw error;
  } finally {
    lines.close();
    child.stdin.end(JSON.stringify({ action: 'stop' }) + '\n');
    const kill = setTimeout(() => child.kill('SIGTERM'), 12_000);
    try {
      const exit = await exited;
      if (!failed) expect(exit).toBe(0);
    } finally { clearTimeout(kill); }
  }
});

test('SSH lost commit response times out, pastes known prefix and ignores late reply', async ({ page }) => {
  test.setTimeout(65_000);
  const child = spawn('/usr/bin/python3', [join(root, 'scripts/machine_question_fixture.py'), binary], {
    cwd: root,
    env: { PATH: '/usr/bin:/bin', LANG: 'C.UTF-8', SODA_TEST_PYTHONPATH: process.env.SODA_TEST_PYTHONPATH ?? '', SODA_TEST_TCP_NODELAY: process.env.SODA_TEST_TCP_NODELAY ?? '' },
    stdio: ['pipe', 'pipe', 'pipe'],
  });
  child.stdin.on('error', () => {});
  let diagnostic = '';
  child.stderr.on('data', chunk => { diagnostic = (diagnostic + String(chunk)).slice(-8192); });
  const lines = createInterface({ input: child.stdout });
  const exited = new Promise<number | null>(resolve => {
    child.once('exit', resolve);
    child.once('error', () => resolve(null));
  });
  let failed = false;
  try {
    const fixture = await new Promise<Fixture>((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('private A/B image fixture was not ready')), 30_000);
      lines.once('line', line => {
        clearTimeout(timer);
        try { resolve(JSON.parse(line) as Fixture); }
        catch { reject(new Error('invalid private fixture readiness')); }
      });
      void exited.then(() => {
        clearTimeout(timer);
        reject(new Error('private A/B image fixture exited before readiness'));
      });
    });
    const browserAsset = await fetch(fixture.url + '/assets/app.js', { signal: AbortSignal.timeout(8000) });
    expect(browserAsset.ok).toBe(true);
    expect(Buffer.from(await browserAsset.arrayBuffer()).equals(await readFile(join(root, 'web/dist/assets/app.js')))).toBe(true);
    const sent: Packet[] = [], received: Packet[] = [];
    let localPosts = 0, commits = 0, held = false, holdId: number | undefined, releaseLate: (() => void) | undefined;
    page.on('request', request => { if (new URL(request.url()).pathname.endsWith('/dropped-file')) localPosts++; });
    await page.routeWebSocket(url => url.pathname.includes('/api/v1/machine-channels/'), route => {
      const server = route.connectToServer();
      route.onMessage(message => {
        if (typeof message === 'string') { const packet = JSON.parse(message) as Packet; sent.push(packet); if (packet.method === 'dropped_file_commit' && ++commits === 2) holdId = packet.id; }
        server.send(message);
      });
      server.onMessage(message => {
        if (typeof message === 'string') { const packet = JSON.parse(message) as Packet; received.push(packet); if (holdId !== undefined && packet.id === holdId) { held = true; releaseLate = () => route.send(message); return; } }
        route.send(message);
      });
    });
    await page.goto(fixture.url);
    await page.getByLabel('ログイントークン').fill(fixture.token);
    await page.getByRole('button', { name: 'ログイン', exact: true }).click();
    await expect(page.locator(`.pane-surface[data-pane-id="${fixture.aPane}"]`)).toBeVisible();
    const picker = page.getByRole('dialog', { name: '接続先を切り替える' });
    const machines = picker.getByLabel('接続先', { exact: true });
    const workspaces = picker.getByLabel('ワークスペース', { exact: true });
    async function selectB() {
      const first = sent.length;
      await page.locator('[data-machine-picker]').click();
      await expect(machines.locator('option', { hasText: 'private native B' })).toBeEnabled();
      await machines.selectOption(fixture.machine);
      await expect(workspaces.locator(`option[value="${fixture.workspace}"]`)).toHaveCount(1);
      await workspaces.selectOption(fixture.workspace);
      await picker.getByRole('button', { name: '切り替える', exact: true }).click();
      await expect(page.locator(`.pane-surface[data-pane-id="${fixture.bPane}"]`)).toBeVisible();
      await expect(input(page)).toBeEnabled();
      await expect.poll(() => sent.slice(first).some(packet => packet.method === 'pane_ack')).toBe(true);
      await input(page).focus();
    }
    const remoteInput = (from: number) => sent.slice(from).flatMap(packet =>
      packet.method === 'pane_input' && packet.params?.data_base64
        ? [Buffer.from(packet.params.data_base64, 'base64url')] : []);
    await selectB();
    await input(page).pressSequentially("stty -echo; printf 'FILE_%s\\n' 'READY'; cat", { delay: 5 });
    await input(page).press('Enter');
    await expect(output(page)).toContainText('FILE_READY');
    const from = sent.length;
    await page.locator('.pane-surface[data-active=true] .terminal-host').evaluate(el => {
      const data = new DataTransfer();
      data.items.add(new File([new Uint8Array([0, 13, 200, 255])], "報告 ' copy.bin"));
      data.items.add(new File([], 'empty.txt', {type: 'text/plain'}));
      data.items.add(new File(['second'], "報告 ' copy.bin"));
      el.dispatchEvent(new DragEvent('drop', {dataTransfer:data, bubbles:true, cancelable:true}));
    });
    await input(page).pressSequentially('AFTER');
    await expect.poll(() => held).toBe(true);
    expect(Buffer.concat(remoteInput(from))).toHaveLength(0);
    const start = Date.now();
    await expect(page.getByRole('alert')).toContainText('確認できません', {timeout:10_000});
    const elapsed = Date.now() - start;
    expect(elapsed).toBeGreaterThan(3_000);
    expect(elapsed).toBeLessThan(10_000);
    const paths = received.flatMap(p => p.result?.path ? [p.result.path] : []);
    expect(paths).toHaveLength(2);
    const quote = (path: string) => "'" + path.replaceAll("'", "'\\''") + "' ";
    await expect.poll(() => Buffer.concat(remoteInput(from)).toString()).toBe(quote(paths[0]!) + 'AFTER');
    expect(await readFile(paths[0]!)).toEqual(Buffer.from([0,13,200,255]));
    expect(await readFile(paths[1]!)).toEqual(Buffer.alloc(0));
    releaseLate!();
    await input(page).pressSequentially('LIVE');
    await input(page).press('Enter');
    await expect(output(page)).toContainText('AFTERLIVE');
    expect(Buffer.concat(remoteInput(from)).toString()).toBe(quote(paths[0]!) + 'AFTERLIVE\r');
    expect(commits).toBe(2);
    expect(localPosts).toBe(0);
    console.log(`SSH commit reply held to RPC timeout: ${elapsed} ms after held reply observed`);
  } catch (error) {
    failed = true;
    if (diagnostic) test.info().annotations.push({ type: 'private fixture', description: diagnostic });
    throw error;
  } finally {
    lines.close();
    child.stdin.end(JSON.stringify({ action: 'stop' }) + '\n');
    const kill = setTimeout(() => child.kill('SIGTERM'), 12_000);
    try {
      const exit = await exited;
      if (!failed) expect(exit).toBe(0);
    } finally { clearTimeout(kill); }
  }
});

test('SSH disk file observes completion or a bounded failure', async ({ page }) => {
  test.skip(process.env.SODA_FILE_LARGE !== '1', 'explicit large transfer');
  test.setTimeout(100_000);
  const child = spawn('/usr/bin/python3', [join(root, 'scripts/machine_question_fixture.py'), binary], {
    cwd: root,
    env: { PATH: '/usr/bin:/bin', LANG: 'C.UTF-8', SODA_TEST_PYTHONPATH: process.env.SODA_TEST_PYTHONPATH ?? '', SODA_TEST_TCP_NODELAY: process.env.SODA_TEST_TCP_NODELAY ?? '' },
    stdio: ['pipe', 'pipe', 'pipe'],
  });
  child.stdin.on('error', () => {});
  let diagnostic = '';
  child.stderr.on('data', chunk => { diagnostic = (diagnostic + String(chunk)).slice(-8192); });
  const lines = createInterface({ input: child.stdout });
  const exited = new Promise<number | null>(resolve => {
    child.once('exit', resolve);
    child.once('error', () => resolve(null));
  });
  let failed = false;
  try {
    const fixture = await new Promise<Fixture>((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('private A/B image fixture was not ready')), 30_000);
      lines.once('line', line => {
        clearTimeout(timer);
        try { resolve(JSON.parse(line) as Fixture); }
        catch { reject(new Error('invalid private fixture readiness')); }
      });
      void exited.then(() => {
        clearTimeout(timer);
        reject(new Error('private A/B image fixture exited before readiness'));
      });
    });
    const browserAsset = await fetch(fixture.url + '/assets/app.js', { signal: AbortSignal.timeout(8000) });
    expect(browserAsset.ok).toBe(true);
    expect(Buffer.from(await browserAsset.arrayBuffer()).equals(await readFile(join(root, 'web/dist/assets/app.js')))).toBe(true);
    const sent: Packet[] = [], received: Packet[] = [];
    let localPosts = 0, chunks = 0, measureStart = 0; const errors: Array<{ms:number;id?:number;code?:string}> = []; const mib = Number(process.env.SODA_FILE_MIB ?? 256);
    expect(Number.isInteger(mib) && mib >= 1 && mib <= 256).toBe(true); const pending = new Map<number, number>(), latencies: number[] = [];
    page.on('request', request => { if (new URL(request.url()).pathname.endsWith('/dropped-file')) localPosts++; });
    // Observe the browser's native socket without proxying or retaining chunk payloads.
    page.on('websocket', ws => {
      if (!ws.url().includes('/api/v1/machine-channels/')) return;
      ws.on('framesent', event => {
        const raw = String(event.payload);
        if (raw.includes('dropped_file_chunk')) { chunks++; const id = /\"id\":(\d+)/.exec(raw); if (id) pending.set(Number(id[1]), Date.now()); } else sent.push(JSON.parse(raw) as Packet);
      });
      ws.on('framereceived', event => {
        const packet = JSON.parse(String(event.payload)) as Packet;
        if (packet.id !== undefined && pending.has(packet.id)) { latencies.push(Date.now() - pending.get(packet.id)!); pending.delete(packet.id); }
        if (packet.error) { errors.push({ms: Date.now() - measureStart, id: packet.id, code: packet.error.code}); if (errors.length > 8) errors.shift(); }
        if (packet.result?.path) received.push(packet);
      });
    });
    await page.goto(fixture.url);
    await page.getByLabel('ログイントークン').fill(fixture.token);
    await page.getByRole('button', { name: 'ログイン', exact: true }).click();
    await expect(page.locator(`.pane-surface[data-pane-id="${fixture.aPane}"]`)).toBeVisible();
    const picker = page.getByRole('dialog', { name: '接続先を切り替える' });
    const machines = picker.getByLabel('接続先', { exact: true });
    const workspaces = picker.getByLabel('ワークスペース', { exact: true });
    async function selectB() {
      const first = sent.length;
      await page.locator('[data-machine-picker]').click();
      await expect(machines.locator('option', { hasText: 'private native B' })).toBeEnabled();
      await machines.selectOption(fixture.machine);
      await expect(workspaces.locator(`option[value="${fixture.workspace}"]`)).toHaveCount(1);
      await workspaces.selectOption(fixture.workspace);
      await picker.getByRole('button', { name: '切り替える', exact: true }).click();
      await expect(page.locator(`.pane-surface[data-pane-id="${fixture.bPane}"]`)).toBeVisible();
      await expect(input(page)).toBeEnabled();
      await expect.poll(() => sent.slice(first).some(packet => packet.method === 'pane_ack')).toBe(true);
      await input(page).focus();
    }
    const remoteInput = (from: number) => sent.slice(from).flatMap(packet =>
      packet.method === 'pane_input' && packet.params?.data_base64
        ? [Buffer.from(packet.params.data_base64, 'base64url')] : []);
    await selectB();
    await input(page).pressSequentially("stty -echo; printf 'FILE_%s\\n' 'READY'; cat", { delay: 5 });
    await input(page).press('Enter');
    await expect(output(page)).toContainText('FILE_READY');
    const source = join(fixture.aDirectory, 'large.bin');
    const handle = await open(source, 'w');
    try { await handle.truncate(mib * 1024 * 1024); } finally { await handle.close(); }
    const chooser = page.waitForEvent('filechooser');
    await page.locator('.pane-surface[data-active=true]').getByRole('button', {name:'ファイルを選ぶ'}).click();
    const start = Date.now(), from = sent.length; measureStart = start;
    await (await chooser).setFiles(source);
    await expect.poll(() => received.some(p => p.result?.path) || sent.slice(from).some(p => p.method === 'dropped_file_cancel'), {timeout:30_000}).toBe(true);
    const observedMs = Date.now() - start;
    const path = received.flatMap(p => p.result?.path ? [p.result.path] : [])[0];
    if (path) {
      const quote = (value: string) => "'" + value.replaceAll("'", "'\\''") + "' ";
      await expect.poll(() => Buffer.concat(remoteInput(from)).toString()).toBe(quote(path));
      const elapsed = Date.now() - start;
      expect((await stat(path)).size).toBe(mib * 1024 * 1024);
      const { createReadStream } = await import('node:fs');
      const { createHash } = await import('node:crypto');
      const hash = async (file:string) => { const digest = createHash('sha256'); for await (const chunk of createReadStream(file)) digest.update(chunk); return digest.digest('hex'); };
      expect(await hash(path)).toBe(await hash(source));
      latencies.sort((a,b) => a-b);
      console.log(`SSH ${mib} MiB picker-to-paste: ${elapsed} ms; ${chunks} chunks, ${latencies.length} ACKs, median ${latencies[Math.floor(latencies.length/2)]} ms, p95 ${latencies[Math.floor(latencies.length*.95)]} ms; errors: ${JSON.stringify(errors)}; SHA-256 verified separately`);
    } else {
      const notice = await page.getByRole('alert').innerText();
      expect(Buffer.concat(remoteInput(from))).toHaveLength(0);
      latencies.sort((a,b) => a-b);
      console.log(`SSH ${mib} MiB no path; cancel observed ${observedMs} ms after picker, ${chunks} chunks, ${latencies.length} ACKs, ACK median ${latencies[Math.floor(latencies.length/2)]} ms, p95 ${latencies[Math.floor(latencies.length*.95)]} ms; notice: ${notice}; errors: ${JSON.stringify(errors)}`);
      expect(notice).toMatch(/待ち時間|確認できません/);
    }
  } catch (error) {
    failed = true;
    if (diagnostic) test.info().annotations.push({ type: 'private fixture', description: diagnostic });
    throw error;
  } finally {
    lines.close();
    child.stdin.end(JSON.stringify({ action: 'stop' }) + '\n');
    const kill = setTimeout(() => child.kill('SIGTERM'), 12_000);
    try {
      const exit = await exited;
      if (!failed) expect(exit).toBe(0);
    } finally { clearTimeout(kill); }
  }
});

test('machine switch discards held SSH paths and keys even after late commit reply', async ({ page }) => {
  test.setTimeout(65_000);
  const child = spawn('/usr/bin/python3', [join(root, 'scripts/machine_question_fixture.py'), binary], {
    cwd: root,
    env: { PATH: '/usr/bin:/bin', LANG: 'C.UTF-8', SODA_TEST_PYTHONPATH: process.env.SODA_TEST_PYTHONPATH ?? '', SODA_TEST_TCP_NODELAY: process.env.SODA_TEST_TCP_NODELAY ?? '' },
    stdio: ['pipe', 'pipe', 'pipe'],
  });
  child.stdin.on('error', () => {});
  let diagnostic = '';
  child.stderr.on('data', chunk => { diagnostic = (diagnostic + String(chunk)).slice(-8192); });
  const lines = createInterface({ input: child.stdout });
  const exited = new Promise<number | null>(resolve => {
    child.once('exit', resolve);
    child.once('error', () => resolve(null));
  });
  let failed = false;
  try {
    const fixture = await new Promise<Fixture>((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('private A/B image fixture was not ready')), 30_000);
      lines.once('line', line => {
        clearTimeout(timer);
        try { resolve(JSON.parse(line) as Fixture); }
        catch { reject(new Error('invalid private fixture readiness')); }
      });
      void exited.then(() => {
        clearTimeout(timer);
        reject(new Error('private A/B image fixture exited before readiness'));
      });
    });
    const browserAsset = await fetch(fixture.url + '/assets/app.js', { signal: AbortSignal.timeout(8000) });
    expect(browserAsset.ok).toBe(true);
    expect(Buffer.from(await browserAsset.arrayBuffer()).equals(await readFile(join(root, 'web/dist/assets/app.js')))).toBe(true);
    const sent: Packet[] = [], received: Packet[] = [];
    let localPosts = 0, commits = 0, held = false, holdId: number | undefined, releaseLate: (() => void) | undefined;
    page.on('request', request => { if (new URL(request.url()).pathname.endsWith('/dropped-file')) localPosts++; });
    await page.routeWebSocket(url => url.pathname.includes('/api/v1/machine-channels/'), route => {
      const server = route.connectToServer();
      route.onMessage(message => {
        if (typeof message === 'string') { const packet = JSON.parse(message) as Packet; sent.push(packet); if (packet.method === 'dropped_file_commit' && ++commits === 2) holdId = packet.id; }
        server.send(message);
      });
      server.onMessage(message => {
        if (typeof message === 'string') { const packet = JSON.parse(message) as Packet; received.push(packet); if (holdId !== undefined && packet.id === holdId) { held = true; releaseLate = () => route.send(message); return; } }
        route.send(message);
      });
    });
    await page.goto(fixture.url);
    await page.getByLabel('ログイントークン').fill(fixture.token);
    await page.getByRole('button', { name: 'ログイン', exact: true }).click();
    await expect(page.locator(`.pane-surface[data-pane-id="${fixture.aPane}"]`)).toBeVisible();
    const picker = page.getByRole('dialog', { name: '接続先を切り替える' });
    const machines = picker.getByLabel('接続先', { exact: true });
    const workspaces = picker.getByLabel('ワークスペース', { exact: true });
    async function selectB() {
      const first = sent.length;
      await page.locator('[data-machine-picker]').click();
      await expect(machines.locator('option', { hasText: 'private native B' })).toBeEnabled();
      await machines.selectOption(fixture.machine);
      await expect(workspaces.locator(`option[value="${fixture.workspace}"]`)).toHaveCount(1);
      await workspaces.selectOption(fixture.workspace);
      await picker.getByRole('button', { name: '切り替える', exact: true }).click();
      await expect(page.locator(`.pane-surface[data-pane-id="${fixture.bPane}"]`)).toBeVisible();
      await expect(input(page)).toBeEnabled();
      await expect.poll(() => sent.slice(first).some(packet => packet.method === 'pane_ack')).toBe(true);
      await input(page).focus();
    }
    const remoteInput = (from: number) => sent.slice(from).flatMap(packet =>
      packet.method === 'pane_input' && packet.params?.data_base64
        ? [Buffer.from(packet.params.data_base64, 'base64url')] : []);
    await selectB();
    await input(page).pressSequentially("stty -echo; printf 'FILE_%s\\n' 'READY'; cat", { delay: 5 });
    await input(page).press('Enter');
    await expect(output(page)).toContainText('FILE_READY');
    const from = sent.length;
    await page.locator('.pane-surface[data-active=true] .terminal-host').evaluate(el => {
      const data = new DataTransfer();
      data.items.add(new File([new Uint8Array([0, 13, 200, 255])], "報告 ' copy.bin"));
      data.items.add(new File([], 'empty.txt', {type: 'text/plain'}));
      data.items.add(new File(['second'], "報告 ' copy.bin"));
      el.dispatchEvent(new DragEvent('drop', {dataTransfer:data, bubbles:true, cancelable:true}));
    });
    await input(page).pressSequentially('AFTER');
    await expect.poll(() => held).toBe(true);
    expect(Buffer.concat(remoteInput(from))).toHaveLength(0);
    await page.locator('[data-machine-picker]').click();
    await machines.selectOption({label:'このPC'});
    await picker.getByRole('button', {name:'切り替える', exact:true}).click();
    await expect(page.locator(`.pane-surface[data-pane-id="${fixture.aPane}"]`)).toBeVisible();
    await expect(input(page)).toBeEnabled();
    releaseLate!();
    await expect(output(page)).toContainText('$');
    await input(page).focus();
    await input(page).pressSequentially("printf 'LOCAL_%s\\n' OK");
    await input(page).press('Enter');
    await expect(output(page)).toContainText('LOCAL_OK');
    expect(Buffer.concat(remoteInput(from))).toHaveLength(0);
    const paths = received.flatMap(p => p.result?.path ? [p.result.path] : []);
    expect(paths).toHaveLength(2);
    expect(await readFile(paths[0]!)).toEqual(Buffer.from([0,13,200,255]));
    expect(await readFile(paths[1]!)).toEqual(Buffer.alloc(0));
    expect(commits).toBe(2);
    expect(localPosts).toBe(0);
  } catch (error) {
    failed = true;
    if (diagnostic) test.info().annotations.push({ type: 'private fixture', description: diagnostic });
    throw error;
  } finally {
    lines.close();
    child.stdin.end(JSON.stringify({ action: 'stop' }) + '\n');
    const kill = setTimeout(() => child.kill('SIGTERM'), 12_000);
    try {
      const exit = await exited;
      if (!failed) expect(exit).toBe(0);
    } finally { clearTimeout(kill); }
  }
});


test('throttled SSH transfer reaches 20 seconds and releases held input', async ({ page }) => {
  test.setTimeout(100_000);
  const child = spawn('/usr/bin/python3', [join(root, 'scripts/machine_question_fixture.py'), binary], {
    cwd: root,
    env: { PATH: '/usr/bin:/bin', LANG: 'C.UTF-8', SODA_TEST_PYTHONPATH: process.env.SODA_TEST_PYTHONPATH ?? '', SODA_TEST_TCP_NODELAY: process.env.SODA_TEST_TCP_NODELAY ?? '' },
    stdio: ['pipe', 'pipe', 'pipe'],
  });
  child.stdin.on('error', () => {});
  let diagnostic = '';
  child.stderr.on('data', chunk => { diagnostic = (diagnostic + String(chunk)).slice(-8192); });
  const lines = createInterface({ input: child.stdout });
  const exited = new Promise<number | null>(resolve => {
    child.once('exit', resolve);
    child.once('error', () => resolve(null));
  });
  let failed = false;
  try {
    const fixture = await new Promise<Fixture>((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('private A/B image fixture was not ready')), 30_000);
      lines.once('line', line => {
        clearTimeout(timer);
        try { resolve(JSON.parse(line) as Fixture); }
        catch { reject(new Error('invalid private fixture readiness')); }
      });
      void exited.then(() => {
        clearTimeout(timer);
        reject(new Error('private A/B image fixture exited before readiness'));
      });
    });
    const browserAsset = await fetch(fixture.url + '/assets/app.js', { signal: AbortSignal.timeout(8000) });
    expect(browserAsset.ok).toBe(true);
    expect(Buffer.from(await browserAsset.arrayBuffer()).equals(await readFile(join(root, 'web/dist/assets/app.js')))).toBe(true);
    const sent: Packet[] = [], received: Packet[] = [];
    let chunks = 0, measureStart = 0; const errors: Array<{ms:number;id?:number;code?:string}> = []; const mib = 64;
    const delayed = new Set<number>();
    await page.routeWebSocket(url => url.pathname.includes('/api/v1/machine-channels/'), route => {
      const server = route.connectToServer();
      route.onMessage(message => {
        if (typeof message === 'string') {
          if (message.includes('dropped_file_chunk')) { const id = /"id":(\d+)/.exec(message); if (id) { delayed.add(Number(id[1])); chunks++; } }
          else sent.push(JSON.parse(message) as Packet);
        }
        server.send(message);
      });
      server.onMessage(message => {
        if (typeof message === 'string') {
          const packet = JSON.parse(message) as Packet;
          if (packet.id !== undefined && delayed.delete(packet.id)) { setTimeout(() => { try { route.send(message); } catch {} }, 600); return; }
          if (packet.error) { errors.push({ms:Date.now()-measureStart, id:packet.id, code:packet.error.code}); if (errors.length > 8) errors.shift(); }
          if (packet.result?.path) received.push(packet);
        }
        route.send(message);
      });
    });
    await page.goto(fixture.url);
    await page.getByLabel('ログイントークン').fill(fixture.token);
    await page.getByRole('button', { name: 'ログイン', exact: true }).click();
    await expect(page.locator(`.pane-surface[data-pane-id="${fixture.aPane}"]`)).toBeVisible();
    const picker = page.getByRole('dialog', { name: '接続先を切り替える' });
    const machines = picker.getByLabel('接続先', { exact: true });
    const workspaces = picker.getByLabel('ワークスペース', { exact: true });
    async function selectB() {
      const first = sent.length;
      await page.locator('[data-machine-picker]').click();
      await expect(machines.locator('option', { hasText: 'private native B' })).toBeEnabled();
      await machines.selectOption(fixture.machine);
      await expect(workspaces.locator(`option[value="${fixture.workspace}"]`)).toHaveCount(1);
      await workspaces.selectOption(fixture.workspace);
      await picker.getByRole('button', { name: '切り替える', exact: true }).click();
      await expect(page.locator(`.pane-surface[data-pane-id="${fixture.bPane}"]`)).toBeVisible();
      await expect(input(page)).toBeEnabled();
      await expect.poll(() => sent.slice(first).some(packet => packet.method === 'pane_ack')).toBe(true);
      await input(page).focus();
    }
    const remoteInput = (from: number) => sent.slice(from).flatMap(packet =>
      packet.method === 'pane_input' && packet.params?.data_base64
        ? [Buffer.from(packet.params.data_base64, 'base64url')] : []);
    await selectB();
    await input(page).pressSequentially("stty -echo; printf 'FILE_%s\\n' 'READY'; cat", { delay: 5 });
    await input(page).press('Enter');
    await expect(output(page)).toContainText('FILE_READY');
    const source = join(fixture.aDirectory, 'large.bin');
    const handle = await open(source, 'w');
    try { await handle.truncate(mib * 1024 * 1024); } finally { await handle.close(); }
    const chooser = page.waitForEvent('filechooser');
    await page.locator('.pane-surface[data-active=true]').getByRole('button', {name:'ファイルを選ぶ'}).click();
    const start = Date.now(), from = sent.length; measureStart = start;
    await (await chooser).setFiles(source);
    await input(page).pressSequentially('HELD');
    await expect(page.getByRole('alert')).toContainText('待ち時間', {timeout:25_000});
    const elapsed = Date.now() - start;
    expect(elapsed).toBeGreaterThanOrEqual(19_000);
    expect(elapsed).toBeLessThan(25_000);
    await expect.poll(() => Buffer.concat(remoteInput(from)).toString()).toBe('HELD');
    expect(received.flatMap(p => p.result?.path ? [p.result.path] : [])).toHaveLength(0);
    await input(page).pressSequentially('LIVE'); await input(page).press('Enter');
    await expect(output(page)).toContainText('HELDLIVE');
    expect(Buffer.concat(remoteInput(from)).toString()).toBe('HELDLIVE\r');
    console.log(`SSH 64 MiB with chunk ACK delayed 600 ms: ${elapsed} ms, ${chunks} chunks, held keys released; errors: ${JSON.stringify(errors)}`);
  } catch (error) {
    failed = true;
    if (diagnostic) test.info().annotations.push({ type: 'private fixture', description: diagnostic });
    throw error;
  } finally {
    lines.close();
    child.stdin.end(JSON.stringify({ action: 'stop' }) + '\n');
    const kill = setTimeout(() => child.kill('SIGTERM'), 12_000);
    try {
      const exit = await exited;
      if (!failed) expect(exit).toBe(0);
    } finally { clearTimeout(kill); }
  }
});


test('unsupported SSH capability explains why files cannot be sent', async ({ page }) => {
  test.setTimeout(65_000);
  const child = spawn('/usr/bin/python3', [join(root, 'scripts/machine_question_fixture.py'), binary], {
    cwd: root,
    env: { PATH: '/usr/bin:/bin', LANG: 'C.UTF-8', SODA_TEST_PYTHONPATH: process.env.SODA_TEST_PYTHONPATH ?? '', SODA_TEST_TCP_NODELAY: process.env.SODA_TEST_TCP_NODELAY ?? '' },
    stdio: ['pipe', 'pipe', 'pipe'],
  });
  child.stdin.on('error', () => {});
  let diagnostic = '';
  child.stderr.on('data', chunk => { diagnostic = (diagnostic + String(chunk)).slice(-8192); });
  const lines = createInterface({ input: child.stdout });
  const exited = new Promise<number | null>(resolve => {
    child.once('exit', resolve);
    child.once('error', () => resolve(null));
  });
  let failed = false;
  try {
    const fixture = await new Promise<Fixture>((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('private A/B image fixture was not ready')), 30_000);
      lines.once('line', line => {
        clearTimeout(timer);
        try { resolve(JSON.parse(line) as Fixture); }
        catch { reject(new Error('invalid private fixture readiness')); }
      });
      void exited.then(() => {
        clearTimeout(timer);
        reject(new Error('private A/B image fixture exited before readiness'));
      });
    });
    const browserAsset = await fetch(fixture.url + '/assets/app.js', { signal: AbortSignal.timeout(8000) });
    expect(browserAsset.ok).toBe(true);
    expect(Buffer.from(await browserAsset.arrayBuffer()).equals(await readFile(join(root, 'web/dist/assets/app.js')))).toBe(true);
    const sent: Packet[] = [], received: Packet[] = [];
    let localPosts = 0;
    page.on('request', request => { if (new URL(request.url()).pathname.endsWith('/dropped-file')) localPosts++; });
    await page.routeWebSocket(url => url.pathname.includes('/api/v1/machine-channels/'), route => {
      const server = route.connectToServer();
      route.onMessage(message => {
        if (typeof message === 'string') sent.push(JSON.parse(message) as Packet);
        server.send(message);
      });
      server.onMessage(message => {
        if (typeof message === 'string') received.push(JSON.parse(message) as Packet);
        route.send(message);
      });
    });
    await page.route('**/api/v1/machines/open', async route => {
      const response = await route.fetch();
      const value = await response.json() as {capabilities:string[]};
      value.capabilities = value.capabilities.filter(capability => capability !== 'dropped-file-upload-v1');
      await route.fulfill({response, json:value});
    });
    await page.goto(fixture.url);
    await page.getByLabel('ログイントークン').fill(fixture.token);
    await page.getByRole('button', { name: 'ログイン', exact: true }).click();
    await expect(page.locator(`.pane-surface[data-pane-id="${fixture.aPane}"]`)).toBeVisible();
    const picker = page.getByRole('dialog', { name: '接続先を切り替える' });
    const machines = picker.getByLabel('接続先', { exact: true });
    const workspaces = picker.getByLabel('ワークスペース', { exact: true });
    async function selectB() {
      const first = sent.length;
      await page.locator('[data-machine-picker]').click();
      await expect(machines.locator('option', { hasText: 'private native B' })).toBeEnabled();
      await machines.selectOption(fixture.machine);
      await expect(workspaces.locator(`option[value="${fixture.workspace}"]`)).toHaveCount(1);
      await workspaces.selectOption(fixture.workspace);
      await picker.getByRole('button', { name: '切り替える', exact: true }).click();
      await expect(page.locator(`.pane-surface[data-pane-id="${fixture.bPane}"]`)).toBeVisible();
      await expect(input(page)).toBeEnabled();
      await expect.poll(() => sent.slice(first).some(packet => packet.method === 'pane_ack')).toBe(true);
      await input(page).focus();
    }
    await selectB();
    await input(page).pressSequentially("stty -echo; printf 'FILE_%s\\n' 'READY'; cat", { delay: 5 });
    await input(page).press('Enter');
    await expect(output(page)).toContainText('FILE_READY');
    const from = sent.length;
    await expect(page.getByText('接続先はファイル送信に対応していません。')).toBeVisible();
    await expect(page.getByRole('button', {name:'ファイルを選ぶ'})).toHaveCount(0);
    const host = page.locator('.pane-surface[data-active=true] .terminal-host');
    const prevented = await host.evaluate(el => {
      const data = new DataTransfer(); data.items.add(new File(['x'], 'unsupported.txt'));
      return !el.dispatchEvent(new DragEvent('drop', {dataTransfer:data, bubbles:true, cancelable:true}));
    });
    expect(prevented).toBe(true);
    await expect(page).toHaveURL(fixture.url + '/');
    expect(sent.slice(from).filter(p => p.method?.startsWith('dropped_file_'))).toHaveLength(0);
    expect(localPosts).toBe(0);
  } catch (error) {
    failed = true;
    if (diagnostic) test.info().annotations.push({ type: 'private fixture', description: diagnostic });
    throw error;
  } finally {
    lines.close();
    child.stdin.end(JSON.stringify({ action: 'stop' }) + '\n');
    const kill = setTimeout(() => child.kill('SIGTERM'), 12_000);
    try {
      const exit = await exited;
      if (!failed) expect(exit).toBe(0);
    } finally { clearTimeout(kill); }
  }
});


test('physical SSH browser socket loss discards held paths and keys', async ({ page }) => {
  test.setTimeout(65_000);
  const child = spawn('/usr/bin/python3', [join(root, 'scripts/machine_question_fixture.py'), binary], {
    cwd: root,
    env: { PATH: '/usr/bin:/bin', LANG: 'C.UTF-8', SODA_TEST_PYTHONPATH: process.env.SODA_TEST_PYTHONPATH ?? '', SODA_TEST_TCP_NODELAY: process.env.SODA_TEST_TCP_NODELAY ?? '' },
    stdio: ['pipe', 'pipe', 'pipe'],
  });
  child.stdin.on('error', () => {});
  let diagnostic = '';
  child.stderr.on('data', chunk => { diagnostic = (diagnostic + String(chunk)).slice(-8192); });
  const lines = createInterface({ input: child.stdout });
  const exited = new Promise<number | null>(resolve => {
    child.once('exit', resolve);
    child.once('error', () => resolve(null));
  });
  let failed = false;
  try {
    const fixture = await new Promise<Fixture>((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('private A/B image fixture was not ready')), 30_000);
      lines.once('line', line => {
        clearTimeout(timer);
        try { resolve(JSON.parse(line) as Fixture); }
        catch { reject(new Error('invalid private fixture readiness')); }
      });
      void exited.then(() => {
        clearTimeout(timer);
        reject(new Error('private A/B image fixture exited before readiness'));
      });
    });
    const browserAsset = await fetch(fixture.url + '/assets/app.js', { signal: AbortSignal.timeout(8000) });
    expect(browserAsset.ok).toBe(true);
    expect(Buffer.from(await browserAsset.arrayBuffer()).equals(await readFile(join(root, 'web/dist/assets/app.js')))).toBe(true);
    const sent: Packet[] = [], received: Packet[] = [];
    let localPosts = 0, commits = 0, held = false, holdId: number | undefined, releaseLate: (() => void) | undefined, closeBrowser: (() => void) | undefined;
    page.on('request', request => { if (new URL(request.url()).pathname.endsWith('/dropped-file')) localPosts++; });
    await page.routeWebSocket(url => url.pathname.includes('/api/v1/machine-channels/'), route => {
      const server = route.connectToServer();
      closeBrowser = () => route.close();
      route.onMessage(message => {
        if (typeof message === 'string') { const packet = JSON.parse(message) as Packet; sent.push(packet); if (packet.method === 'dropped_file_commit' && ++commits === 2) holdId = packet.id; }
        server.send(message);
      });
      server.onMessage(message => {
        if (typeof message === 'string') { const packet = JSON.parse(message) as Packet; received.push(packet); if (holdId !== undefined && packet.id === holdId) { held = true; releaseLate = () => route.send(message); return; } }
        route.send(message);
      });
    });
    await page.goto(fixture.url);
    await page.getByLabel('ログイントークン').fill(fixture.token);
    await page.getByRole('button', { name: 'ログイン', exact: true }).click();
    await expect(page.locator(`.pane-surface[data-pane-id="${fixture.aPane}"]`)).toBeVisible();
    const picker = page.getByRole('dialog', { name: '接続先を切り替える' });
    const machines = picker.getByLabel('接続先', { exact: true });
    const workspaces = picker.getByLabel('ワークスペース', { exact: true });
    async function selectB() {
      const first = sent.length;
      await page.locator('[data-machine-picker]').click();
      await expect(machines.locator('option', { hasText: 'private native B' })).toBeEnabled();
      await machines.selectOption(fixture.machine);
      await expect(workspaces.locator(`option[value="${fixture.workspace}"]`)).toHaveCount(1);
      await workspaces.selectOption(fixture.workspace);
      await picker.getByRole('button', { name: '切り替える', exact: true }).click();
      await expect(page.locator(`.pane-surface[data-pane-id="${fixture.bPane}"]`)).toBeVisible();
      await expect(input(page)).toBeEnabled();
      await expect.poll(() => sent.slice(first).some(packet => packet.method === 'pane_ack')).toBe(true);
      await input(page).focus();
    }
    const remoteInput = (from: number) => sent.slice(from).flatMap(packet =>
      packet.method === 'pane_input' && packet.params?.data_base64
        ? [Buffer.from(packet.params.data_base64, 'base64url')] : []);
    await selectB();
    await input(page).pressSequentially("stty -echo; printf 'FILE_%s\\n' 'READY'; cat", { delay: 5 });
    await input(page).press('Enter');
    await expect(output(page)).toContainText('FILE_READY');
    const from = sent.length;
    await page.locator('.pane-surface[data-active=true] .terminal-host').evaluate(el => {
      const data = new DataTransfer();
      data.items.add(new File([new Uint8Array([0, 13, 200, 255])], "報告 ' copy.bin"));
      data.items.add(new File([], 'empty.txt', {type: 'text/plain'}));
      data.items.add(new File(['second'], "報告 ' copy.bin"));
      el.dispatchEvent(new DragEvent('drop', {dataTransfer:data, bubbles:true, cancelable:true}));
    });
    await input(page).pressSequentially('AFTER');
    await expect.poll(() => held).toBe(true);
    expect(Buffer.concat(remoteInput(from))).toHaveLength(0);
    closeBrowser!();
    await expect(page.locator('.connection')).not.toHaveText('接続済み');
    releaseLate!();
    await expect(page.locator('.connection')).toHaveText('接続済み', {timeout:25_000});
    await expect(page.locator(`.pane-surface[data-pane-id="${fixture.bPane}"]`)).toBeVisible();
    await expect(input(page)).toBeEnabled();
    await input(page).focus();
    await input(page).pressSequentially('LIVE'); await input(page).press('Enter');
    await expect(output(page)).toContainText('LIVE');
    expect(Buffer.concat(remoteInput(from)).toString()).toBe('LIVE\r');
    const paths = received.flatMap(p => p.result?.path ? [p.result.path] : []);
    expect(paths).toHaveLength(2);
    expect(await readFile(paths[0]!)).toEqual(Buffer.from([0,13,200,255]));
    expect(await readFile(paths[1]!)).toEqual(Buffer.alloc(0));
    expect(commits).toBe(2);
    expect(localPosts).toBe(0);
  } catch (error) {
    failed = true;
    if (diagnostic) test.info().annotations.push({ type: 'private fixture', description: diagnostic });
    throw error;
  } finally {
    lines.close();
    child.stdin.end(JSON.stringify({ action: 'stop' }) + '\n');
    const kill = setTimeout(() => child.kill('SIGTERM'), 12_000);
    try {
      const exit = await exited;
      if (!failed) expect(exit).toBe(0);
    } finally { clearTimeout(kill); }
  }
});
