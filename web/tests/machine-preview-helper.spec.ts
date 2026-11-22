import { expect, test, type BrowserContext, type Page } from '@playwright/test';
import { spawn, type ChildProcess } from 'node:child_process';
import { randomBytes, randomUUID } from 'node:crypto';
import { access, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { binary, root } from './harness';
import { previewSocket, type App } from './preview-preparation-socket';

interface Target { workspace_id: string; pane_id: string; run_id: string }
interface Helper { status: string; viewer_id: string; helper_id: string; origin: string; target: Target }
interface Fixture {
  url: string;
  token: string;
  machine: string;
  internalB: string;
  gates: string;
  aWorkspace: string;
  workspace: string;
  aPane: string;
  bPane: string;
  aRun: string;
  bRun: string;
  ports: { A: number; B: number };
}

function onExit(child: ChildProcess): Promise<number | null> {
  return new Promise((resolve, reject) => {
    child.once('exit', resolve);
    child.once('error', reject);
  });
}

async function observeUpgrade(context: BrowserContext, page: Page) {
  const devtools = await context.newCDPSession(page);
  const urls = new Map<string, string>();
  const origins = new Map<string, string>();
  devtools.on('Network.webSocketCreated', ({ requestId, url }) => urls.set(requestId, url));
  devtools.on('Network.webSocketWillSendHandshakeRequest', ({ requestId, request }) => {
    const origin = Object.entries(request.headers).find(([key]) => key.toLowerCase() === 'origin')?.[1];
    const url = urls.get(requestId);
    if (url && typeof origin === 'string') origins.set(url, origin);
  });
  await devtools.send('Network.enable');
  return origins;
}

const panel = (page: Page) => page.getByRole('region', { name: 'Webプレビューの表示許可' });
const open = (page: Page) => page.getByRole('button', { name: 'Webプレビュー', exact: true });
const badge = (page: Page) => panel(page).getByRole('status');

async function permit(page: Page): Promise<string> {
  await open(page).click();
  await panel(page).getByRole('button', { name: '表示を許可して手動で接続' }).click();
  await expect(badge(page)).toContainText('ヘルパー未接続');
  return (await panel(page).locator('[data-preview-viewer-id]').innerText()).trim();
}

async function request(page: Page, socketUrl: string, method: string, params: unknown) {
  return page.evaluate(({ socketUrl, method, params }) => new Promise<{ result?: unknown; error?: { code: string } }>((resolve, reject) => {
    const socket = new WebSocket(socketUrl, 'soda.v1');
    const deadline = setTimeout(() => { socket.close(); reject(new Error('WebSocket fixture request timed out')); }, 3500);
    socket.onmessage = event => {
      const reply = JSON.parse(String(event.data));
      if (reply.event === 'welcome') socket.send(JSON.stringify({ id: 1, method, params }));
      if (reply.id === 1) { clearTimeout(deadline); socket.close(); resolve(reply); }
    };
    socket.onerror = () => { clearTimeout(deadline); reject(new Error('fixture WebSocket failed')); };
  }), { socketUrl, method, params });
}

test('served Vue pairs the browser PC helper with the current OpenSSH preview viewer', async ({ browser }) => {
  const instrumented = process.env.SODA_PREVIEW_TEST_BACKEND;
  test.skip(!instrumented, 'requires isolated physical-write gates');
  const preparations = process.env.SODA_PREVIEW_PREPARATIONS === '1';
  const offers = process.env.SODA_PREVIEW_OFFERS === '1';
  const args = [join(root, 'scripts/machine_question_fixture.py'), binary, instrumented!];
  if (preparations) args.push('preparations');
  if (offers) args.push('offers');
  const backend = spawn('/usr/bin/python3', args, {
    cwd: root,
    env: { PATH: '/usr/bin:/bin', LANG: 'C.UTF-8', SODA_TEST_PYTHONPATH: process.env.SODA_TEST_PYTHONPATH ?? '' },
    stdio: ['pipe', 'pipe', 'pipe'],
  });
  backend.stdin.on('error', () => {});
  let backendErrors = '';
  backend.stderr.on('data', text => { backendErrors += String(text); });
  const exited = onExit(backend);
  const lines = createInterface({ input: backend.stdout });
  const ready = new Promise<Fixture>((resolve, reject) => {
    lines.once('line', line => {
      try { resolve(JSON.parse(line) as Fixture); } catch { reject(new Error('invalid preview readiness')); }
    });
    void exited.then(() => reject(new Error(`preview fixture exited before readiness ${backendErrors}`)), reject);
  });
  const context = await browser.newContext();
  let helperContext: BrowserContext | undefined;
  const processes: ChildProcess[] = [];
  let complete = false;
  try {
    const fixture = await ready;
    const executable = process.env.SODA_TEST_SODACTL_BIN ?? join(root, 'target/release/sodactl');
    const asset = await fetch(fixture.url + '/assets/app.js', { signal: AbortSignal.timeout(8000) });
    expect(asset.ok).toBe(true);
    expect(Buffer.from(await asset.arrayBuffer()).equals(await readFile(join(root, 'web/dist/assets/app.js')))).toBe(true);
    const login = await fetch(fixture.url + '/api/v1/login', {
      method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ token: fixture.token }),
    });
    expect(login.status).toBe(200);
    const session = login.headers.get('set-cookie')?.match(/^soda_rust_session=([^;]+)/)?.[1];
    expect(session?.length).toBe(43);

    function helper(viewer: string, remote = false, key = session!) {
      const args = ['preview', 'helper', '--url', fixture.url, '--viewer', viewer];
      if (remote) args.push('--machine', fixture.machine);
      const process = spawn(executable, args, {
        cwd: fixture.gates, env: { PATH: '/usr/bin:/bin', LANG: 'C.UTF-8', SODA_SESSION: key }, stdio: ['ignore', 'pipe', 'pipe'],
      });
      processes.push(process);
      let output = '', errors = '';
      process.stdout.on('data', chunk => { output += String(chunk); });
      process.stderr.on('data', chunk => { errors += String(chunk); });
      const ended = new Promise<number | null>((resolve, reject) => {
        process.once('close', resolve);
        process.once('error', reject);
      });
      return {
        output: () => output,
        errors: () => errors,
        ended,
        stop: () => process.kill('SIGTERM'),
        async ready(): Promise<Helper> {
          await expect.poll(() => output.trim(), { message: 'native helper emits its first ready line' }).toMatch(/^\{.*\}$/s);
          return JSON.parse(output) as Helper;
        },
      };
    }

    const a = await context.newPage(), b = await context.newPage();
    const aOrigins = await observeUpgrade(context, a), bOrigins = await observeUpgrade(context, b);
    await a.goto(fixture.url);
    await a.getByLabel('ログイントークン').fill(fixture.token);
    await a.getByRole('button', { name: 'ログイン', exact: true }).click();
    await expect(a.locator('.connection')).toHaveText('接続済み');
    const cookie = (await context.cookies()).find(row => row.name === 'soda_rust_session');
    expect(cookie?.value).toBeDefined();
    expect(cookie?.value).not.toBe(session);
    await b.goto(fixture.url);
    await expect(b.locator('.connection')).toHaveText('接続済み');
    await a.clock.install();
    await b.clock.install();
    async function selectB(page: Page) {
      const picker = page.getByRole('dialog', { name: '接続先を切り替える' });
      await page.locator('[data-machine-picker]').click();
      const machines = picker.getByLabel('接続先', { exact: true });
      await expect(machines.locator('option', { hasText: 'private native B' })).toBeEnabled();
      await machines.selectOption(fixture.machine);
      await picker.getByLabel('ワークスペース', { exact: true }).selectOption(fixture.workspace);
      await picker.getByRole('button', { name: '切り替える', exact: true }).click();
      await expect(page.locator(`.pane-surface[data-pane-id="${fixture.bPane}"]`)).toBeVisible();
    }
    await selectB(b);

    const targetA = { workspace_id: fixture.aWorkspace, pane_id: fixture.aPane, run_id: fixture.aRun };
    const targetB = { workspace_id: fixture.workspace, pane_id: fixture.bPane, run_id: fixture.bRun };
    const remoteUrl = () => [...bOrigins.keys()].filter(url => url.includes('/machine-channels/')).at(-1);
    const localUrl = () => [...aOrigins.keys()].find(url => new URL(url).pathname === '/api/v1/ws');
    const localViewer = await permit(a), oldViewer = await permit(b);
    await expect.poll(localUrl).toBeDefined();
    await expect.poll(remoteUrl).toBeDefined();
    const oldUrl = remoteUrl()!;
    for (const [page, route, target, port] of [[a, localUrl()!, targetA, fixture.ports.A], [b, oldUrl, targetB, fixture.ports.B]] as const) {
      const registered = await request(page, route, 'preview_register', { ...target, name: 'Observed app', port });
      expect(registered.error).toBeUndefined();
      expect(registered.result).toBeDefined();
    }
    const unauthorized = helper(localViewer, false, 'A'.repeat(43));
    await expect(unauthorized.ended).resolves.toBe(3);
    expect(unauthorized.output()).toBe('');
    const wrong = helper(localViewer, true);
    await expect(wrong.ended).resolves.toBe(1);
    expect(wrong.output()).toBe('');
    expect(wrong.errors()).toContain('preview_not_found');
    const liveA = helper(localViewer), firstB = helper(oldViewer, true);
    const [aReady, bReady] = await Promise.all([liveA.ready(), firstB.ready()]);
    expect(aReady).toEqual({ status: 'helper_ready', viewer_id: localViewer, helper_id: expect.any(String), origin: aOrigins.get(localUrl()!), target: targetA });
    expect(bReady).toEqual({ status: 'helper_ready', viewer_id: oldViewer, helper_id: expect.any(String), origin: bOrigins.get(oldUrl), target: targetB });
    expect(bReady.origin).not.toBe(fixture.internalB);
    await a.clock.fastForward(30_000);
    await b.clock.fastForward(30_000);
    await expect(badge(a)).toContainText('ヘルパー接続中');
    await expect(badge(b)).toContainText('ヘルパー接続中');
    const occupied = helper(oldViewer, true);
    await expect(occupied.ended).resolves.toBe(1);
    expect(occupied.errors()).toContain('preview_busy');
    expect(occupied.output()).toBe('');
    firstB.stop();
    await expect(firstB.ended).resolves.toBe(0);
    expect(firstB.errors()).toBe('');
    expect(firstB.output().trim().split('\n')).toHaveLength(1);
    await b.clock.fastForward(30_000);
    await expect(badge(b)).toContainText('ヘルパー未接続');

    const mark = (name: string) => writeFile(join(fixture.gates, name), '');
    const reached = (name: string) => expect.poll(async () => {
      try { await access(join(fixture.gates, name)); return true; } catch { return false; }
    }, { intervals: [10, 20, 30], timeout: 2200, message: `isolated fixture reached ${name}` }).toBe(true);
    await mark('arm-helper');
    await reached('armed-helper');
    const cut = helper(oldViewer, true);
    await reached('assigned-helper');
    const cutLease = JSON.parse(await readFile(join(fixture.gates, 'assigned-helper'), 'utf8')) as Pick<Helper, 'viewer_id' | 'helper_id'>;
    expect(cutLease).toEqual({ viewer_id: oldViewer, helper_id: expect.any(String) });
    expect(cutLease.helper_id).not.toBe(bReady.helper_id);
    await b.clock.fastForward(30_000);
    await expect(badge(b)).toContainText('ヘルパー接続中', { timeout: 1600 });
    expect(cut.output()).toBe('');
    await mark('arm-wire');
    await reached('ready-wire');
    backend.stdin.write(JSON.stringify({ action: 'disconnect' }) + '\n');
    await reached('ended-wire');
    await expect(cut.ended).resolves.toBe(1);
    expect(cut.output()).toBe('');

    const stale = await b.request.get(fixture.url + new URL(oldUrl).pathname, {
      headers: { Origin: fixture.url, Connection: 'Upgrade', Upgrade: 'websocket', 'Sec-WebSocket-Version': '13',
        'Sec-WebSocket-Key': 'MDEyMzQ1Njc4OWFiY2RlZg==', 'Sec-WebSocket-Protocol': 'soda.v1' }, timeout: 4000,
    });
    expect([401, 404, 409]).toContain(stale.status());
    await expect(open(b)).toBeEnabled({ timeout: 15_000 });
    await expect.poll(remoteUrl).not.toBe(oldUrl);
    const freshViewer = await permit(b);
    expect(freshViewer).not.toBe(oldViewer);
    const freshUrl = remoteUrl()!;
    const expired = await request(b, freshUrl, 'preview_helper_renew', cutLease);
    expect(expired.error).toEqual({ code: 'preview_not_found' });
    const renewedOld = helper(oldViewer, true);
    await expect(renewedOld.ended).resolves.toBe(1);
    expect(renewedOld.errors()).toContain('preview_not_found');
    const next = helper(freshViewer, true);
    const nextReady = await next.ready();
    expect(nextReady.viewer_id).toBe(freshViewer);
    expect(nextReady.helper_id).not.toBe(cutLease.helper_id);
    expect(nextReady.origin).toBe(bOrigins.get(freshUrl));
    await a.clock.fastForward(30_000);
    await expect(panel(a).locator('[data-preview-viewer-id]')).toHaveText(localViewer);
    await expect(badge(a)).toContainText('ヘルパー接続中');
    expect(JSON.parse(liveA.output()).helper_id).toBe(aReady.helper_id);
    // Keep the physical SSH link and CLI authenticated. Only the browser's B WebSocket retires.
    await b.close();
    await expect(next.ended).resolves.toBe(1);
    expect(next.errors()).toContain('preview_not_found');
    expect(next.output().trim().split('\n')).toHaveLength(1);
    await a.clock.fastForward(30_000);
    await expect(badge(a)).toContainText('ヘルパー接続中');
    liveA.stop();
    await expect(liveA.ended).resolves.toBe(0);
    if (preparations) {
      backend.stdin.write(JSON.stringify({ action: 'register-preparations' }) + '\n');
      const remote = await context.newPage();
      const origins = await observeUpgrade(context, remote);
      await remote.goto(fixture.url);
      await expect(remote.locator('.connection')).toHaveText('接続済み');
      await selectB(remote);
      const routeB = () => [...origins.keys()].filter(url => url.includes('/machine-channels/')).at(-1);
      await expect.poll(routeB).toBeDefined();
      const beforeRoute = routeB()!;
      const beforeViewer = await permit(remote);
      const bHelper = helper(beforeViewer, true);
      const live = await bHelper.ready();
      expect(live.origin).toBe(origins.get(beforeRoute));
      const oldLease = { viewer_id: beforeViewer, helper_id: live.helper_id };

      const requesterA = await previewSocket(a, localUrl()!, 'preparation-a-owner');
      const rawHelperA = await previewSocket(a, localUrl()!, 'preparation-a-helper');
      const requesterB = await previewSocket(remote, beforeRoute, 'preparation-b-old-owner');
      async function registered(
        socket: Awaited<ReturnType<typeof previewSocket>>, target: Target,
      ): Promise<App> {
        let app: App | undefined;
        await expect.poll(async () => {
          const listed = await socket.call('preview_list', target);
          app = listed.result?.apps?.find(row => row.name === 'Prepared PTY app');
          return app?.id;
        }).toEqual(expect.any(String));
        return app!;
      }
      const params = (target: Target, app: App, viewer_id: string) => ({
        ...target, id: app.id, expected_generation: app.generation, viewer_id,
      });
      const appA = await registered(requesterA, targetA);
      const appB = await registered(requesterB, targetB);
      const attachedA = await rawHelperA.call('preview_helper_attach', { viewer_id: localViewer });
      const aLease = { viewer_id: localViewer, helper_id: attachedA.result?.helper_id };
      expect(aLease.helper_id).toEqual(expect.any(String));
      const heldA = await requesterA.call('preview_prepare', params(targetA, appA, localViewer));
      expect(heldA.result?.request_id).toEqual(expect.any(String));

      await mark('arm-preparation');
      await reached('armed-preparation');
      const oldResult = requesterB.call('preview_prepare', params(targetB, appB, beforeViewer));
      void oldResult.catch(() => {});
      await reached('committed-preparation');
      const committed = JSON.parse(await readFile(join(fixture.gates, 'committed-preparation'), 'utf8')) as {
        request_id: string; viewer_id: string; helper_id: string;
      };
      expect(committed).toEqual({ request_id: expect.any(String), ...oldLease });
      await mark('arm-preparation-wire');
      await reached('ready-preparation-wire');
      backend.stdin.write(JSON.stringify({ action: 'disconnect' }) + '\n');
      await reached('ended-preparation-wire');
      await expect(oldResult).resolves.toEqual({ closed: true });
      await expect(bHelper.ended).resolves.toBe(1);

      await expect(open(remote)).toBeEnabled({ timeout: 15_000 });
      await expect.poll(routeB).not.toBe(beforeRoute);
      const currentRoute = routeB()!;
      const currentViewer = await permit(remote);
      expect(currentViewer).not.toBe(committed.viewer_id);
      const nextRequester = await previewSocket(remote, currentRoute, 'preparation-b-new-owner');
      const nextHelper = await previewSocket(remote, currentRoute, 'preparation-b-new-helper');
      for (const method of ['preview_helper_renew', 'preview_helper_work']) {
        expect((await nextHelper.call(method, oldLease)).error).toEqual({ code: 'preview_not_found' });
      }
      const fresh = await nextHelper.call('preview_helper_attach', { viewer_id: currentViewer });
      const currentLease = { viewer_id: currentViewer, helper_id: fresh.result?.helper_id };
      expect(currentLease.helper_id).toEqual(expect.any(String));
      expect(currentLease.helper_id).not.toBe(committed.helper_id);
      expect((await nextHelper.call('preview_helper_work', currentLease)).result).toEqual({ job: null });
      const nowB = await nextRequester.call('preview_prepare', params(targetB, appB, currentViewer));
      expect(nowB.result?.request_id).toEqual(expect.any(String));
      expect(nowB.result?.request_id).not.toBe(committed.request_id);
      expect((await nextHelper.call('preview_helper_work', currentLease)).result?.job).toEqual({
        request_id: nowB.result?.request_id, app: appB,
      });
      expect((await nextHelper.call('preview_helper_work', currentLease)).result).toEqual({ job: null });
      expect((await rawHelperA.call('preview_helper_work', aLease)).result?.job).toEqual({
        request_id: heldA.result?.request_id, app: appA,
      });
      await expect(panel(a).locator('[data-preview-viewer-id]')).toHaveText(localViewer);
      await nextHelper.close();
      await nextRequester.close();
      await rawHelperA.close();
      await requesterA.close();
      await remote.close();
    }
    if (offers) {
      backend.stdin.write(JSON.stringify({ action: 'register-preparations' }) + '\n');
      const remote = await context.newPage();
      const remoteOrigins = await observeUpgrade(context, remote);
      await remote.goto(fixture.url);
      await expect(remote.locator('.connection')).toHaveText('接続済み');
      await selectB(remote);

      helperContext = await browser.newContext();
      await helperContext.addCookies([{
        name: 'soda_rust_session', value: session!, url: fixture.url, httpOnly: true,
      }]);
      const helperPage = await helperContext.newPage();
      const helperOrigins = await observeUpgrade(helperContext, helperPage);
      await helperPage.goto(fixture.url);
      await expect(helperPage.locator('.connection')).toHaveText('接続済み');
      await selectB(helperPage);

      const scopeUrl = (rows: Map<string, string>) => [...rows.keys()].filter(url => url.includes('/machine-channels/')).at(-1);
      const remoteRoute = () => scopeUrl(remoteOrigins);
      const helperRoute = () => scopeUrl(helperOrigins);
      await expect.poll(remoteRoute).toBeDefined();
      await expect.poll(helperRoute).toBeDefined();

      async function issue(
        page: Page, route: string, helperPage: Page, helperRoute: string, target: Target, key: string,
      ) {
        const requester = await previewSocket(page, route, `${key}-owner`);
        const viewer = await previewSocket(page, route, `${key}-viewer`);
        const helper = await previewSocket(helperPage, helperRoute, `${key}-helper`);
        let app: App | undefined;
        await expect.poll(async () => {
          const result = await requester.call('preview_list', target);
          app = result.result?.apps?.find(candidate => candidate.name === 'Prepared PTY app');
          return app?.id;
        }).toEqual(expect.any(String));
        const watched = await viewer.call('preview_watch', { ...target, view_id: randomUUID() });
        const viewer_id = watched.result?.viewer_id;
        expect(viewer_id).toEqual(expect.any(String));
        const attached = await helper.call('preview_helper_attach', { viewer_id });
        const lease = { viewer_id, helper_id: attached.result?.helper_id };
        expect(lease.helper_id).toEqual(expect.any(String));
        const prepared = await requester.call('preview_prepare', {
          ...target, id: app!.id, expected_generation: app!.generation, viewer_id,
        });
        const request_id = prepared.result?.request_id;
        expect(request_id).toEqual(expect.any(String));
        expect((await helper.call('preview_helper_work', lease)).result?.job).toEqual({ request_id, app });
        const origin = `http://p${randomUUID().replaceAll('-', '')}.localhost:54000`;
        const endpoint = {
          request_id, origin, url: `${origin}/.soda-preview/bootstrap#${randomBytes(32).toString('base64url')}`,
          expires_at_ms: Date.now() + 120_000,
        };
        expect((await helper.call('preview_helper_ready', { ...endpoint, ...lease })).result).toEqual({ ready: true });
        return { requester, viewer, helper, lease, endpoint, view: { viewer_id, request_id } };
      }

      const aRoute = localUrl()!;
      const activeA = await issue(a, aRoute, a, aRoute, targetA, 'offer-a');
      expect((await activeA.viewer.call('preview_offer_get', activeA.view)).result).toEqual(activeA.endpoint);
      expect((await activeA.viewer.call('preview_view_accept', activeA.view)).result)
        .toEqual({ request_id: activeA.view.request_id, status: 'view_opened' });
      expect((await activeA.requester.call('preview_view_status', { request_id: activeA.view.request_id })).result)
        .toEqual({ request_id: activeA.view.request_id, status: 'view_opened' });
      await activeA.requester.close();

      const oldRoute = remoteRoute()!;
      const oldHelperRoute = helperRoute()!;
      const oldB = await issue(remote, oldRoute, helperPage, oldHelperRoute, targetB, 'offer-b-old');
      expect((await oldB.requester.call('preview_offer_get', oldB.view)).error)
        .toEqual({ code: 'preview_not_found' });
      await mark('arm-offer');
      await reached('armed-offer');
      const sentAt = performance.now();
      const oldResponse = oldB.viewer.call('preview_offer_get', oldB.view);
      void oldResponse.catch(() => {});
      await reached('committed-offer');
      const committed = JSON.parse(await readFile(join(fixture.gates, 'committed-offer'), 'utf8')) as {
        request_id: string; viewer_id: string; helper_id: string;
      };
      expect(committed).toEqual({ request_id: oldB.view.request_id, ...oldB.lease });
      await mark('arm-offer-wire');
      await reached('ready-offer-wire');
      backend.stdin.write(JSON.stringify({ action: 'disconnect' }) + '\n');
      await reached('ended-offer-wire');
      expect(performance.now() - sentAt).toBeLessThan(4_000);
      await expect(oldResponse).resolves.toEqual({ closed: true });

      await expect(open(remote)).toBeEnabled({ timeout: 15_000 });
      await expect(open(helperPage)).toBeEnabled({ timeout: 15_000 });
      await expect.poll(remoteRoute).not.toBe(oldRoute);
      await expect.poll(helperRoute).not.toBe(oldHelperRoute);
      const freshRoute = remoteRoute()!;
      const probe = await previewSocket(remote, freshRoute, 'offer-b-new-probe');
      expect((await probe.call('preview_offer_get', oldB.view)).error).toEqual({ code: 'preview_not_found' });
      expect((await probe.call('preview_helper_renew', oldB.lease)).error).toEqual({ code: 'preview_not_found' });
      await probe.close();
      const freshB = await issue(remote, freshRoute, helperPage, helperRoute()!, targetB, 'offer-b-new');
      expect(freshB.view.request_id).not.toBe(committed.request_id);
      expect(freshB.lease.viewer_id).not.toBe(committed.viewer_id);
      expect(freshB.lease.helper_id).not.toBe(committed.helper_id);
      expect((await freshB.viewer.call('preview_offer_get', freshB.view)).result).toEqual(freshB.endpoint);
      expect((await freshB.viewer.call('preview_view_accept', freshB.view)).result)
        .toEqual({ request_id: freshB.view.request_id, status: 'view_opened' });
      expect((await freshB.viewer.call('preview_view_close', freshB.view)).result).toEqual({ removed: true });
      expect((await activeA.viewer.call('preview_offer_get', activeA.view)).result).toEqual(activeA.endpoint);
      expect((await activeA.viewer.call('preview_view_close', activeA.view)).result).toEqual({ removed: true });
      await freshB.helper.close();
      await freshB.viewer.close();
      await freshB.requester.close();
      await activeA.helper.close();
      await activeA.viewer.close();
      await remote.close();
    }
    complete = true;
  } finally {
    for (const process of processes) if (process.exitCode === null) process.kill('SIGTERM');
    await helperContext?.close();
    await context.close();
    if (complete) backend.stdin.write(JSON.stringify({ action: 'stop' }) + '\n');
    else backend.kill('SIGTERM');
    backend.stdin.end();
    const code = await exited;
    lines.close();
    if (complete) expect(code, backendErrors).toBe(0);
  }
});
