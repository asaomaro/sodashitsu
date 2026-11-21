<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref, shallowReactive, shallowRef, watch } from 'vue';
import { type Client, type PreviewConnection, type PreviewViewerTarget, OperationError } from '../client';
import type { PreviewApp, PreviewOffer } from '../preview';
import type { UUID } from '../protocol';

const props = defineProps<{
  client: Client;
  connection: PreviewConnection;
  target: PreviewViewerTarget;
  visible: boolean;
  current: () => boolean;
}>();
const emit = defineEmits<{ close: [] }>();
const { client, connection, target } = props;
const viewer = shallowRef<{ id: UUID; helperConnected: boolean } | null>(null);
const busy = ref(false);
const feedback = ref('');
const apps = shallowRef<PreviewApp[]>([]);
const name = ref('');
const port = ref<number>();
const frame = ref<HTMLIFrameElement>();

type Stage = 'preparing' | 'bootstrap' | 'registering' | 'navigating' | 'accepting' | 'active';
interface Opening {
  viewer: UUID;
  request?: UUID;
  candidate?: PreviewApp;
  stage: Stage;
  released: boolean;
  origin?: string;
  navigation?: UUID;
}
const opening = shallowRef<Opening>();
let closed = false;
let requested = false;
let refreshTimer: ReturnType<typeof setTimeout> | undefined;
let offerTimer: ReturnType<typeof setTimeout> | undefined;
let openingTimer: ReturnType<typeof setTimeout> | undefined;
let polling = false;

function current(): boolean { return !closed && props.current(); }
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
  const item = shallowReactive<Opening>({ viewer: id, candidate, request, stage: 'preparing', released: false });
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
  if (!id || opening.value || !current()) return;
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
  if (opening.value?.stage === 'active') {
    offerTimer = setTimeout(() => { void findOffer(); }, 3_000);
  } else if (props.visible || opening.value?.origin) {
    offerTimer = setTimeout(() => { void findOffer(); }, delay);
  }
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
  if (!owns(item) || !frame.value) return;
  if (endpoint.expires_at_ms <= Date.now()) throw new OperationError('preview_expired');
  frame.value.src = endpoint.url;
}

async function findOffer(): Promise<void> {
  const id = viewer.value?.id;
  const before = opening.value;
  const active = before?.stage === 'active';
  const mounted = before?.origin !== undefined;
  if (!id || !watching(id) || (!props.visible && !mounted) || polling) return;
  if (before && !before.request) return;
  let selected: PreviewOffer | undefined, item = before;
  const same = () => watching(id) && opening.value === before;
  polling = true;
  try {
    const offers = await client.listPreviewOffers(connection, target, id, same);
    if (!same()) return;
    if (active) {
      if (!offers.some(offer => offer.status === 'view_opened' && offer.request_id === before.request)) {
        before.released = true;
        await failOpening(before, failure(new OperationError('preview_not_found')));
      }
      return;
    }
    if (mounted) {
      if (!offers.some(offer => offer.request_id === before.request)) {
        before.released = true;
        await failOpening(before, failure(new OperationError('preview_not_found')));
      }
      return;
    }
    if (!props.visible) return;
    selected = offers.find(offer => offer.status === 'ready' && (!before || offer.request_id === before.request));
    if (!selected) return;
    if (before?.candidate && (selected.app.id !== before.candidate.id || selected.app.generation !== before.candidate.generation)) {
      throw new OperationError('preview_changed');
    }
    item = before ?? beginOpening(id, undefined, selected.request_id);
    await mountOffer(item);
  } catch (error) {
    if (mounted && error instanceof OperationError && ['preview_not_found', 'preview_changed'].includes(error.code)) {
      before.released = true;
      await failOpening(before, failure(error));
    } else if (item && !mounted) await failOpening(item, failure(error));
    else if (same()) feedback.value = failure(error);
  } finally {
    polling = false;
    scheduleOffers();
  }
}

async function bootstrapAuthorized(event: MessageEvent): Promise<void> {
  const item = opening.value, node = frame.value;
  if (!item || !item.request || !item.origin || item.stage !== 'bootstrap' || !owns(item) || !node?.contentWindow ||
      event.source !== node.contentWindow || event.origin !== item.origin || !event.data ||
      typeof event.data !== 'object' || event.data.type !== 'soda-preview-authorized' || Object.keys(event.data).length !== 1) return;
  const navigation = crypto.randomUUID();
  item.stage = 'registering';
  item.navigation = navigation;
  const valid = () => owns(item) && frame.value === node && item.navigation === navigation;
  try {
    await client.readPreviewNavigation(connection, { viewer_id: item.viewer, request_id: item.request }, navigation, valid);
    if (!valid()) return;
    item.stage = 'navigating';
    node.contentWindow?.postMessage({ type: 'soda-preview-navigate', navigation_id: navigation }, item.origin);
  } catch (error) {
    await failOpening(item, failure(error));
  }
}

async function appLoaded(event: Event): Promise<void> {
  const item = opening.value, node = frame.value;
  if (!item || !item.request || !item.navigation || item.stage !== 'navigating' || event.target !== node || !owns(item)) return;
  const navigation = item.navigation, view = { viewer_id: item.viewer, request_id: item.request };
  const valid = () => owns(item) && frame.value === node && item.navigation === navigation;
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

async function release(): Promise<void> {
  clearTimeout(refreshTimer);
  clearTimeout(offerTimer);
  viewer.value = null;
  apps.value = [];
  const hadPermission = requested;
  requested = false;
  try { await clearOpening(); }
  finally {
    if (hadPermission) await client.unwatchPreviewViewer(connection.epoch, target, connection);
  }
}

async function watchViewer(expected?: UUID): Promise<void> {
  if (!current()) return;
  requested = true;
  if (!expected) busy.value = true;
  try {
    const result = await client.watchPreviewViewer(connection.epoch, target, expected,
      () => current() && requested, connection);
    if (!current() || !requested) return;
    viewer.value = result;
    refreshTimer = setTimeout(() => { void watchViewer(result.id); }, 30_000);
    if (!expected) await loadApps(result.id);
    scheduleOffers(0);
  } catch (error) {
    if (current() && requested) {
      feedback.value = failure(error);
      await release().catch(() => {});
    }
  } finally {
    if (!expected) busy.value = false;
  }
}

async function revoke(): Promise<void> {
  busy.value = true;
  feedback.value = '';
  try { await release(); }
  catch (error) { if (current()) feedback.value = failure(error); }
  finally { busy.value = false; }
}

watch(() => props.visible, visible => {
  if (visible) {
    if (viewer.value) void loadApps(viewer.value.id).catch(() => {});
  }
  if (opening.value?.stage !== 'active') scheduleOffers(0);
});
onMounted(() => window.addEventListener('message', bootstrapAuthorized));
onBeforeUnmount(() => {
  closed = true;
  window.removeEventListener('message', bootstrapAuthorized);
  void release().catch(() => {});
});
</script>

<template>
  <section class="preview-view" aria-label="Webプレビューの表示許可">
    <div class="terminal-toolbar">
      <div class="terminal-heading">
        <strong>Webプレビュー</strong>
        <small v-if="viewer" role="status">許可済み <code>{{ viewer.id }}</code> · {{ viewer.helperConnected ? 'ヘルパー接続中' : 'ヘルパー未接続' }}</small>
        <small v-if="feedback" role="status">{{ feedback }}</small>
      </div>
      <button v-if="viewer" :disabled="busy" @click="revoke">許可を取り消す</button>
      <button v-else :disabled="busy" @click="watchViewer()">このペインでの表示を許可</button>
      <button class="quiet" @click="emit('close')">閉じる</button>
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
          <button v-if="app.state === 'registered'" :disabled="!!opening || busy" @click="openApp(app)">開く</button>
          <span v-else>停止済み</span>
        </li>
      </ul>
      <div v-if="opening" class="preview-toolbar">
        <span role="status">{{ opening.stage === 'active' ? 'プレビュー表示中' : 'プレビューを開いています…' }}</span>
        <button class="quiet" @click="closeApp">{{ opening.stage === 'active' ? 'プレビューを閉じる' : '開くのを取り消す' }}</button>
      </div>
      <iframe v-if="opening?.origin" :key="opening.request" ref="frame" v-show="opening.stage === 'active'"
        class="preview-frame" title="Webプレビューアプリ" sandbox="allow-scripts allow-same-origin allow-forms allow-downloads"
        referrerpolicy="no-referrer" :allow="`local-network-access ${opening.origin}; local-network ${opening.origin}; loopback-network ${opening.origin}`"
        @load="appLoaded" />
    </template>
  </section>
</template>
