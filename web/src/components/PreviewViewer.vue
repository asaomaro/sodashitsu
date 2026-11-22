<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowReactive, shallowRef, watch } from 'vue';
import { type Client, type PreviewConnection, type PreviewController, type PreviewViewerTarget, OperationError } from '../client';
import type { PreviewApp, PreviewOffer } from '../preview';
import { readPreviewHelperProof } from '../preview-helper-proof';
import type { UUID } from '../protocol';

const props = defineProps<{
  client: Client;
  connection: PreviewConnection;
  target: PreviewViewerTarget;
  captureController: (view: UUID) => PreviewController | undefined;
  machine?: UUID;
  visible: boolean;
  current: () => boolean;
}>();
const emit = defineEmits<{ close: [] }>();
const { client, connection, target } = props;
const viewer = shallowRef<{ id: UUID; helperConnected: boolean } | null>(null);
const busy = ref(false);
const feedback = ref('');
const helperFailure = ref('');
const helperStarting = ref(false);
const granting = ref(false);
const releasing = ref(false);
const permissionAction = ref<HTMLButtonElement>();
const apps = shallowRef<PreviewApp[]>([]);
const name = ref('');
const port = ref<number>();

type Stage = 'preparing' | 'bootstrap' | 'registering' | 'navigating' | 'accepting' | 'active';
interface Opening {
  viewer: UUID;
  request?: UUID;
  candidate?: PreviewApp;
  name?: string;
  stage: Stage;
  released: boolean;
  origin?: string;
  navigation?: UUID;
}
const opening = shallowRef<Opening>();
const displays = shallowReactive(new Map<UUID, Opening>());
const selectedDisplay = ref<UUID>();
const frames = new WeakMap<Opening, HTMLIFrameElement>();
const mountedViews = computed(() => {
  const pending = opening.value;
  const accepted = [...displays.values()];
  return pending?.origin ? [...accepted, pending] : accepted;
});

interface Permission {
  target: PreviewViewerTarget;
  controller?: PreviewController;
  manual: boolean;
  requested: boolean;
  viewer?: UUID;
  renewal?: Promise<boolean>;
}

const permission = shallowRef<Permission>();
const previewPanel = ref<HTMLElement>();
const permitWaiting = computed(() => granting.value || releasing.value);
const manualOptions = computed(() => {
  const p = permission.value, id = viewer.value?.id;
  if (!p?.manual || !id) return;
  const origin = "'" + location.origin.replaceAll("'", "'\\''") + "'";
  const machine = props.machine ? ` --machine ${props.machine}` : '';
  return {
    login: 'export SODA_SESSION="$(sodactl login --url ' + origin + ')"',
    helper: `sodactl preview helper --url ${origin} --viewer ${id}${machine}`,
  };
});

let closed = false;
let firstGrant = true;
let helperAttempt: AbortController | undefined;
let removal: Promise<void> | undefined;
let refreshTimer: ReturnType<typeof setTimeout> | undefined;
let offerTimer: ReturnType<typeof setTimeout> | undefined;
let openingTimer: ReturnType<typeof setTimeout> | undefined;
let polling = false;

function current(): boolean { return !closed && props.current(); }
function hasPermission(p: Permission): boolean { return current() && permission.value === p; }
function currentPermission(p: Permission): boolean { return hasPermission(p) && (p.controller?.current() ?? true); }
function watching(id: UUID): boolean { return current() && viewer.value?.id === id; }
function owns(item: Opening): boolean { return watching(item.viewer) && opening.value === item; }

function failure(error: unknown): string {
  if (error instanceof OperationError) {
    switch (error.code) {
      case 'preview_not_found': case 'preview_changed': case 'preview_expired':
        return 'プレビューの対象または期限が変わりました。もう一度開いてください。';
      case 'preview_gateway_unavailable': case 'preview_viewer_required':
        return 'この表示にヘルパーを接続してから開いてください。';
      case 'preview_name_exists': return '同じ名前のアプリが登録済みです。';
      case 'capacity': case 'preview_capacity': return 'この機器のプレビューが上限に達しました。';
      case 'stale_connection': case 'stale_view': return '操作元の接続が変わりました。もう一度接続してください。';
    }
  }
  return 'プレビューの操作を完了できませんでした。';
}

async function releaseOpening(item: Opening): Promise<void> {
  if (!item.request || item.released) return;
  item.released = true;
  if (item.origin || !item.candidate) {
    await client.closePreview(connection, { viewer_id: item.viewer, request_id: item.request });
  } else {
    await client.cancelPreview(connection, item.request);
  }
}

function clearOpening(): Promise<void> {
  clearTimeout(openingTimer);
  const item = opening.value;
  opening.value = undefined;
  return item ? releaseOpening(item) : Promise.resolve();
}

async function failOpening(item: Opening, message: string): Promise<void> {
  if (!owns(item)) return;
  feedback.value = message;
  await clearOpening().catch(() => {});
  scheduleOffers();
}

function beginOpening(id: UUID, candidate?: PreviewApp, request?: UUID): Opening {
  const item = shallowReactive<Opening>({ viewer: id, candidate, request, name: candidate?.name, stage: 'preparing', released: false });
  opening.value = item;
  feedback.value = '';
  openingTimer = setTimeout(() => {
    const message = item.stage === 'bootstrap'
      ? 'プレビューに接続できませんでした。ブラウザーのローカルネットワークへのアクセス権限を確認してください。'
      : item.origin ? 'プレビューアプリの応答を確認できませんでした。' : 'ヘルパーからの応答がありませんでした。';
    void failOpening(item, message);
  }, 25_000);
  return item;
}

async function loadApps(id: UUID): Promise<void> {
  const next = await client.listPreviewApps(connection, target, () => watching(id));
  if (watching(id)) apps.value = next;
}

async function registerApp(): Promise<void> {
  const id = viewer.value?.id, number = port.value;
  if (!id || busy.value || !current() || number === undefined || !Number.isInteger(number)) return;
  busy.value = true;
  feedback.value = '';
  try {
    await client.registerPreviewApp(connection, target, name.value, number, () => watching(id));
    if (!watching(id)) return;
    name.value = '';
    port.value = undefined;
    await loadApps(id);
  } catch (error) {
    if (watching(id)) feedback.value = failure(error);
  } finally {
    busy.value = false;
  }
}

async function openApp(app: PreviewApp): Promise<void> {
  const id = viewer.value?.id;
  if (!id || !viewer.value?.helperConnected || opening.value || !current()) return;
  const item = beginOpening(id, app);
  try {
    item.request = await client.preparePreview(connection, target, app, id, () => owns(item));
    if (!owns(item)) { await releaseOpening(item); return; }
    scheduleOffers(0);
  } catch (error) {
    await failOpening(item, failure(error));
  }
}

function scheduleOffers(delay = 750): void {
  clearTimeout(offerTimer);
  if (!current() || !viewer.value) return;
  if (props.visible || opening.value?.origin || displays.size) {
    offerTimer = setTimeout(() => { void findOffer(); }, props.visible ? delay : 3_000);
  }
}

function bindFrame(item: Opening, node: unknown): void {
  if (node instanceof HTMLIFrameElement) frames.set(item, node);
  else frames.delete(item);
}

function detachDisplay(id: UUID): Opening | undefined {
  const item = displays.get(id);
  if (!item) return;
  displays.delete(id);
  if (selectedDisplay.value === id) selectedDisplay.value = [...displays.keys()].at(-1);
  return item;
}

async function mountOffer(item: Opening): Promise<void> {
  if (!item.request) return;
  const view = { viewer_id: item.viewer, request_id: item.request };
  // Ownership of a delivered offer belongs to the view even if the mount fails.
  const endpoint = await client.getPreviewEndpoint(connection, view, () => owns(item));
  if (!owns(item)) return;
  item.origin = endpoint.origin;
  item.stage = 'bootstrap';
  await nextTick();
  const node = frames.get(item);
  if (!owns(item) || !node) return;
  if (endpoint.expires_at_ms <= Date.now()) throw new OperationError('preview_expired');
  node.src = endpoint.url;
}

async function findOffer(): Promise<void> {
  const id = viewer.value?.id;
  const before = opening.value;
  const mounted = before?.origin !== undefined;
  if (!id || !watching(id) || (!props.visible && !mounted && !displays.size) || polling) return;
  if (before && !before.request) return;
  const accepted = [...displays.keys()];
  let item = before;
  const same = () => watching(id) && opening.value === before;
  const lost = new OperationError('preview_not_found');
  let listed = false;
  polling = true;
  try {
    const offers = await client.listPreviewOffers(connection, target, id, same);
    if (!same()) return;
    listed = true;
    for (const request of accepted) {
      if (!offers.some(offer => offer.status === 'view_opened' && offer.request_id === request) && detachDisplay(request)) {
        feedback.value = failure(lost);
      }
    }
    if (mounted) {
      if (!offers.some(offer => offer.request_id === before.request)) {
        before.released = true;
        await failOpening(before, failure(lost));
      }
      return;
    }
    if (!props.visible) return;
    const selected: PreviewOffer | undefined = offers.find(offer =>
      offer.status === 'ready' && (!before || offer.request_id === before.request));
    if (!selected) return;
    if (before?.candidate && (selected.app.id !== before.candidate.id || selected.app.generation !== before.candidate.generation)) {
      throw new OperationError('preview_changed');
    }
    item = before ?? beginOpening(id, undefined, selected.request_id);
    item.name = selected.app.name;
    await mountOffer(item);
  } catch (error) {
    if (!listed && same() && error instanceof OperationError && ['preview_not_found', 'preview_changed'].includes(error.code)) {
      for (const request of accepted) detachDisplay(request);
      if (mounted) {
        before.released = true;
        await failOpening(before, failure(error));
      } else if (item) await failOpening(item, failure(error));
      else feedback.value = failure(error);
    } else if (item && !mounted) await failOpening(item, failure(error));
    else if (same()) feedback.value = failure(error);
  } finally {
    polling = false;
    scheduleOffers();
  }
}

async function bootstrapAuthorized(event: MessageEvent): Promise<void> {
  const item = opening.value, node = item && frames.get(item);
  if (!item || !item.request || !item.origin || item.stage !== 'bootstrap' || !owns(item) || !node?.contentWindow ||
      event.source !== node.contentWindow || event.origin !== item.origin || !event.data ||
      typeof event.data !== 'object' || event.data.type !== 'soda-preview-authorized' || Object.keys(event.data).length !== 1) return;
  const navigation = crypto.randomUUID();
  item.stage = 'registering';
  item.navigation = navigation;
  const valid = () => owns(item) && frames.get(item) === node && item.navigation === navigation;
  try {
    await client.readPreviewNavigation(connection, { viewer_id: item.viewer, request_id: item.request }, navigation, valid);
    if (!valid()) return;
    item.stage = 'navigating';
    node.contentWindow?.postMessage({ type: 'soda-preview-navigate', navigation_id: navigation }, item.origin);
  } catch (error) {
    await failOpening(item, failure(error));
  }
}

async function appLoaded(item: Opening, event: Event): Promise<void> {
  const node = frames.get(item);
  if (!item.request || !item.navigation || item.stage !== 'navigating' || event.target !== node || !owns(item)) return;
  const navigation = item.navigation, view = { viewer_id: item.viewer, request_id: item.request };
  const valid = () => owns(item) && frames.get(item) === node && item.navigation === navigation;
  item.stage = 'accepting';
  try {
    while (valid()) {
      if (props.visible && await client.readPreviewNavigation(connection, view, navigation, valid)) {
        if (!valid()) return;
        if (await client.acceptPreview(connection, view, valid, () => props.visible)) {
          if (!valid()) return;
          clearTimeout(openingTimer);
          item.navigation = undefined;
          item.stage = 'active';
          displays.set(view.request_id, item);
          selectedDisplay.value = view.request_id;
          opening.value = undefined;
          scheduleOffers();
          return;
        }
      }
      await new Promise(resolve => setTimeout(resolve, 300));
    }
  } catch (error) {
    await failOpening(item, failure(error));
  }
}

async function closeApp(): Promise<void> {
  try { await clearOpening(); }
  catch (error) { if (current()) feedback.value = failure(error); }
  scheduleOffers();
}

async function closeDisplay(): Promise<void> {
  const focused = document.activeElement;
  const restoreFocus = previewPanel.value?.contains(focused);
  const request = selectedDisplay.value;
  const item = request === undefined ? undefined : detachDisplay(request);
  if (!item) return;
  await nextTick();
  const active = document.activeElement;
  if (restoreFocus && props.visible && current() &&
      (active === focused || !focused?.isConnected && active === document.body)) {
    permissionAction.value?.focus();
  }
  try { await releaseOpening(item); }
  catch (error) { if (current()) feedback.value = failure(error); }
  scheduleOffers();
}

function release(): Promise<void> {
  if (removal) return removal;
  const old = permission.value;
  permission.value = undefined;
  helperAttempt?.abort();
  helperAttempt = undefined;
  helperStarting.value = false;
  granting.value = false;
  clearTimeout(refreshTimer);
  clearTimeout(offerTimer);
  viewer.value = null;
  apps.value = [];
  displays.clear();
  selectedDisplay.value = undefined;
  releasing.value = true;
  const cleanup = clearOpening();
  const stop = old?.controller && old.viewer
    ? old.controller.connection.client.stopPreviewHelper(old.controller, old.viewer) : Promise.resolve();
  const unwatch = old?.requested
    ? client.unwatchPreviewViewer(connection.epoch, old.target, connection, old.viewer) : Promise.resolve();
  removal = Promise.allSettled([cleanup, stop, unwatch]).then(([, , result]) => {
    if (result.status === 'rejected') throw result.reason;
  }).finally(() => {
    removal = undefined;
    releasing.value = false;
  });
  return removal;
}

function scheduleRefresh(p: Permission): void {
  clearTimeout(refreshTimer);
  if (!currentPermission(p) || !p.viewer) return;
  refreshTimer = setTimeout(() => { void renew(p); }, 30_000);
}

function renew(p: Permission): Promise<boolean> {
  p.renewal ??= renewViewer(p).finally(() => { p.renewal = undefined; });
  return p.renewal;
}

async function renewViewer(p: Permission): Promise<boolean> {
  const expected = p.viewer;
  if (!expected || !currentPermission(p)) return false;
  clearTimeout(refreshTimer);
  try {
    const result = await client.watchPreviewViewer(connection.epoch, p.target, expected,
      () => currentPermission(p), connection);
    if (!currentPermission(p)) return false;
    if (p.controller && viewer.value?.helperConnected && !result.helperConnected && !helperAttempt) {
      helperFailure.value = 'ヘルパーの接続が切れました。';
    }
    viewer.value = result;
    scheduleOffers(0);
    scheduleRefresh(p);
    return result.helperConnected;
  } catch (error) {
    if (hasPermission(p)) {
      helperFailure.value = error instanceof OperationError && error.code === 'preview_not_found'
        ? '表示許可の期限が切れました。'
        : failure(error);
      await release().catch(() => {});
    }
    return false;
  }
}

async function startHelper(p: Permission): Promise<void> {
  const { controller, viewer: id } = p;
  if (!controller || !id || !currentPermission(p) || helperAttempt) return;
  clearTimeout(refreshTimer);
  const attempt = new AbortController();
  helperAttempt = attempt;
  if (previewPanel.value?.contains(document.activeElement)) previewPanel.value.focus();
  helperStarting.value = true;
  helperFailure.value = '';
  const operation = controller.connection.client;
  const active = () => currentPermission(p) && helperAttempt === attempt && !attempt.signal.aborted;
  try {
    try {
      await operation.startPreviewHelper(controller, id, active);
    } catch (error) {
      if (!active() || !(error instanceof OperationError) || error.code !== 'authentication_required') throw error;
      const locator = await operation.probePreviewHelper(controller, id, active);
      if (!active()) return;
      const proof = await readPreviewHelperProof(locator, attempt.signal);
      if (!active()) return;
      await operation.startPreviewHelper(controller, id, active, proof);
    }
    if (p.renewal) await p.renewal;
    if (active() && !await renewViewer(p) && active()) {
      helperFailure.value = 'ヘルパーの接続を確認できませんでした。';
      await operation.stopPreviewHelper(controller, id).catch(() => {});
    }
  } catch (error) {
    if (!active()) return;
    helperFailure.value = error instanceof DOMException && error.name === 'TimeoutError'
      ? 'ブラウザーでPCを確認できませんでした。ローカルネットワークへのアクセス権限を確認してください。'
      : failure(error);
    if (error instanceof OperationError && ['preview_not_found', 'preview_changed', 'stale_connection'].includes(error.code)) {
      await release().catch(() => {});
    } else {
      await operation.stopPreviewHelper(controller, id).catch(() => {});
    }
  } finally {
    if (helperAttempt === attempt) {
      helperAttempt = undefined;
      helperStarting.value = false;
      scheduleRefresh(p);
    }
  }
}

async function grant(manual = false): Promise<void> {
  if (!current() || permission.value || removal) return;
  const selection = { ...target, view_id: firstGrant ? target.view_id : crypto.randomUUID() };
  firstGrant = false;
  let controller: PreviewController | undefined;
  if (!manual) {
    try {
      controller = props.captureController(selection.view_id);
    } catch (error) {
      helperFailure.value = failure(error);
      return;
    }
    if (!controller) {
      helperFailure.value = '操作元の接続を確認できませんでした。';
      return;
    }
  }
  const p: Permission = { target: selection, controller, manual, requested: false };
  if (previewPanel.value?.contains(document.activeElement)) previewPanel.value.focus();
  permission.value = p;
  granting.value = true;
  feedback.value = '';
  helperFailure.value = '';
  try {
    const binding = controller?.remote
      ? await controller.connection.client.bindPreviewHelper(controller, () => currentPermission(p)) : undefined;
    if (!currentPermission(p)) return;
    p.requested = true;
    const selected = await client.watchPreviewViewer(connection.epoch, selection, undefined,
      () => currentPermission(p), connection, binding);
    if (!currentPermission(p)) return;
    p.viewer = selected.id;
    viewer.value = selected;
    void loadApps(selected.id).catch(error => { if (watching(selected.id)) feedback.value = failure(error); });
    scheduleOffers(0);
    if (controller && !selected.helperConnected) await startHelper(p);
    else scheduleRefresh(p);
  } catch (error) {
    if (hasPermission(p)) {
      helperFailure.value = failure(error);
      await release().catch(() => {});
    }
  } finally {
    if (permission.value === p) granting.value = false;
  }
}

function retryHelper(): void {
  if (permitWaiting.value || helperStarting.value) return;
  if (permission.value) void startHelper(permission.value);
  else void grant();
}

async function manualHelper(): Promise<void> {
  if (!current() || releasing.value) return;
  try {
    if (permission.value) await release();
    if (current()) await grant(true);
  } catch (error) {
    if (current()) helperFailure.value = failure(error);
  }
}

function checkManualHelper(): void {
  const active = permission.value;
  if (active?.manual) void renew(active);
}

async function revoke(): Promise<void> {
  feedback.value = '';
  helperFailure.value = '';
  try { await release(); }
  catch (error) { if (current()) feedback.value = failure(error); }
  await nextTick();
  if (current() && props.visible) permissionAction.value?.focus();
}

watch(() => permission.value?.controller?.current(), ready => {
  if (ready === false && current()) {
    helperFailure.value = '操作元の接続が変わりました。もう一度接続してください。';
    void release().catch(() => {});
  }
}, { flush: 'sync' });

watch(() => props.visible, visible => {
  if (visible) {
    if (viewer.value) void loadApps(viewer.value.id).catch(() => {});
    scheduleOffers(0);
  }
});
onMounted(() => {
  window.addEventListener('message', bootstrapAuthorized);
  if (props.visible) previewPanel.value?.focus();
});
onBeforeUnmount(() => {
  closed = true;
  window.removeEventListener('message', bootstrapAuthorized);
  void release().catch(() => {});
});
</script>

<template>
  <section ref="previewPanel" class="preview-view" tabindex="-1" aria-label="Webプレビューの表示許可"
    @keydown.stop @keyup.stop @copy.stop @cut.stop @paste.stop @wheel.stop>
    <div class="terminal-toolbar">
      <div class="terminal-heading">
        <strong>Webプレビュー</strong>
        <small v-if="viewer" role="status">許可済み <code data-preview-viewer-id>{{ viewer.id }}</code> · {{ viewer.helperConnected ? 'ヘルパー接続中' : helperStarting ? 'ヘルパーを自動起動しています…' : 'ヘルパー未接続' }}</small>
        <small v-if="feedback" role="status">{{ feedback }}</small>
        <small v-if="helperFailure" data-preview-helper-failure role="status">{{ helperFailure }}</small>
      </div>
      <button v-if="permission" ref="permissionAction" @click="revoke">許可を取り消す</button>
      <button v-else ref="permissionAction" :disabled="permitWaiting" @click="grant()">このペインでの表示を許可</button>
      <button v-if="helperFailure && !viewer?.helperConnected && !permission?.manual"
        class="quiet" :disabled="permitWaiting || helperStarting" @click="retryHelper">ヘルパーの自動起動を再試行</button>
      <button v-if="!permission?.manual && !viewer?.helperConnected"
        class="quiet" :disabled="permitWaiting || helperStarting" @click="manualHelper">表示を許可して手動で接続</button>
      <button v-if="permission?.manual && viewer?.helperConnected" type="button" class="quiet"
        @click="checkManualHelper">接続を確認</button>
      <button class="quiet" @click="emit('close')">閉じる</button>
    </div>
    <div v-if="manualOptions && !viewer?.helperConnected" class="preview-manual">
      <p>このブラウザーを使うPCのsodactlで、現在のURLにログインしてから実行してください。</p>
      <code data-preview-helper-login>{{ manualOptions.login }}</code>
      <code data-preview-helper-command>{{ manualOptions.helper }}</code>
      <button type="button" class="quiet" @click="checkManualHelper">接続を確認</button>
    </div>
    <template v-if="viewer">
      <form class="preview-register" @submit.prevent="registerApp">
        <label>アプリ名 <input v-model="name" maxlength="80" required></label>
        <label>ポート <input v-model.number="port" type="number" min="1" max="65535" step="1" required></label>
        <button type="submit" :disabled="busy">アプリを登録</button>
        <button type="button" class="quiet" :disabled="busy" @click="loadApps(viewer.id).catch(error => feedback = failure(error))">一覧を更新</button>
      </form>
      <ul v-if="apps.length" class="preview-apps" aria-label="登録済みアプリ">
        <li v-for="app in apps" :key="app.id">
          <span>{{ app.name }} · {{ app.port }}</span>
          <button v-if="app.state === 'registered'" :disabled="!viewer.helperConnected || !!opening || busy" @click="openApp(app)">開く</button>
          <span v-else>停止済み</span>
        </li>
      </ul>
      <div v-if="opening" class="preview-toolbar">
        <span role="status">プレビューを開いています…</span>
        <button class="quiet" @click="closeApp">開くのを取り消す</button>
      </div>
      <div v-if="displays.size" class="preview-toolbar">
        <span role="status">プレビュー表示中</span>
        <label v-if="displays.size > 1">表示するアプリ
          <select v-model="selectedDisplay">
            <option v-for="[request, item] in displays" :key="request" :value="request">{{ item.name }} · {{ request.slice(0, 8) }}</option>
          </select>
        </label>
        <button class="quiet" @click="closeDisplay">プレビューを閉じる</button>
      </div>
      <iframe v-for="item in mountedViews" :key="item.request" :ref="node => bindFrame(item, node)"
        v-show="item.stage === 'active' && selectedDisplay === item.request"
        class="preview-frame" title="Webプレビューアプリ" sandbox="allow-scripts allow-same-origin allow-forms allow-downloads"
        referrerpolicy="no-referrer" :allow="`local-network-access ${item.origin}; local-network ${item.origin}; loopback-network ${item.origin}`"
        @load="event => appLoaded(item, event)" />
    </template>
  </section>
</template>
