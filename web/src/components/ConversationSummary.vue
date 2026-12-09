<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue';
import { OperationError, type Client } from '../client';
import { summaryEfforts, summaryEngine, summarySettings, type ConversationSource,
  type ConversationSummary, type SummaryCatalog, type SummaryEngine, type SummaryPane,
  type SummarySettings, type SummarySettingsSnapshot } from '../agent-summary';
import type { UUID } from '../protocol';

const props = defineProps<{
  client: Client;
  pane: SummaryPane;
  machine?: UUID;
  current: () => boolean;
}>();
const emit = defineEmits<{ close: [] }>();
const dialog = ref<HTMLDialogElement>(), heading = ref<HTMLElement>();
const source = shallowRef<ConversationSource | null>();
const summary = shallowRef<ConversationSummary | null>(null);
const catalog = shallowRef<SummaryCatalog>();
const settingsKey = () => `sodashitsu.summary.settings.${props.machine ?? 'local'}`;
const settings = ref<SummarySettings>((props.machine ? savedSettings() : undefined) ?? { kind: 'claude', model: '', effort: '' });
const confirmedSettings = ref<SummarySettings>({ kind: 'claude', model: '', effort: '' });
const notificationSummary = ref(true), autoUpdate = ref(false), settingsReady = ref(!!props.machine), settingsSaving = ref(false);
let settingsRevision: UUID | null = null, settingsVersion = 0, draftRevision: UUID | null = null;
const settingsDirty = ref(false), settingsConflict = ref(false);
function editSettings(): void {
  if (!settingsDirty.value) draftRevision = settingsRevision;
  settingsDirty.value = true;
}
const settingsOpen = ref(false), modelLoading = ref(false), sourceLoading = ref(true), reading = ref(false);
const problem = ref(''), settingsProblem = ref(''), composing = ref(false), cancelling = ref(false);
const generation = shallowRef<AbortController>();
let subscription: UUID | undefined, closed = false, modelRequest = 0, cacheRequest = 0;
const socket = props.client.summaryConnection();
const live = () => !closed && socket() && props.current();
const engineName = (kind: SummaryEngine) => ({claude:'Claude Code',codex:'Codex',muse:'Muse',agy:'Antigravity CLI',copilot:'Copilot CLI',grok:'Grok',cursor:'Cursor'})[kind];
const availableEfforts = computed(() => catalog.value?.models.find(row => row.id === settings.value.model)?.efforts
  ?? summaryEfforts[settings.value.kind]);
const unsupportedEffort = computed(() => settings.value.effort !== '' &&
  !availableEfforts.value.includes(settings.value.effort));
const validSelection = computed(() => {
  if (unsupportedEffort.value) return false;
  try { summarySettings(settings.value); return true; } catch { return false; }
});
const generationSettings = computed(() => props.machine ? settings.value : confirmedSettings.value);
const validGenerationSelection = computed(() => {
  if (props.machine) return validSelection.value;
  const selection = generationSettings.value;
  try { summarySettings(selection); } catch { return false; }
  const model = catalog.value?.kind === selection.kind
    ? catalog.value.models.find(row => row.id === selection.model) : undefined;
  return !selection.effort || !model || model.efforts.includes(selection.effort);
});

function savedSettings(): SummarySettings | undefined {
  try {
    const value = localStorage.getItem(settingsKey());
    if (value !== null) return summarySettings(JSON.parse(value));
  } catch { /* Settings are optional. */ }
}
function settingsChanged(snapshot: SummarySettingsSnapshot): void {
  if (props.machine || !live()) return;
  settingsVersion++;
  settingsRevision = snapshot.revision;
  confirmedSettings.value = snapshot.settings
    ? { kind: snapshot.settings.kind, model: snapshot.settings.model, effort: snapshot.settings.effort }
    : { kind: 'claude', model: '', effort: '' };
  settingsReady.value = true;
  if (settingsDirty.value) {
    settingsConflict.value = draftRevision !== snapshot.revision;
    return;
  }
  if (snapshot.settings) {
    const { kind, model, effort, notification_summary, auto_update } = snapshot.settings;
    settings.value = { kind, model, effort };
    notificationSummary.value = notification_summary;
    autoUpdate.value = auto_update;
  } else {
    settings.value = { kind: 'claude', model: '', effort: '' };
    notificationSummary.value = true;
    autoUpdate.value = false;
  }
  settingsReady.value = true;
  catalog.value = undefined;
  if (settingsOpen.value) void queryModels();
}

async function loadSettings(): Promise<void> {
  const version = settingsVersion;
  try {
    const snapshot = await props.client.readSummarySettings(live);
    if (live() && version === settingsVersion) settingsChanged(snapshot);
  } catch {
    if (live() && version === settingsVersion) settingsProblem.value = '設定を読み込めませんでした。';
  }
}

async function saveSettings(): Promise<void> {
  if (props.machine) {
    try {
      localStorage.setItem(settingsKey(), JSON.stringify(summarySettings(settings.value)));
      settingsProblem.value = '設定を保存しました。';
    } catch { settingsProblem.value = '設定を保存できませんでした。'; }
    return;
  }
  if (!settingsReady.value || settingsSaving.value) return;
  settingsSaving.value = true;
  const version = settingsVersion;
  try {
    const snapshot = await props.client.saveSummarySettings(settingsDirty.value ? draftRevision : settingsRevision,
      { ...summarySettings(settings.value), notification_summary: notificationSummary.value, auto_update: autoUpdate.value }, live);
    if (live() && (version === settingsVersion || settingsRevision === snapshot.revision)) {
      settingsDirty.value = false;
      settingsConflict.value = false;
      settingsChanged(snapshot);
      settingsProblem.value = '設定を保存しました。';
    } else if (live()) settingsProblem.value = '保存後に設定が更新されました。現在の設定を確認してください。';
  } catch {
    if (live()) {
      await loadSettings();
      settingsProblem.value = settingsReady.value ? '設定を保存できませんでした。現在の設定を確認してください。' : '設定を保存できませんでした。設定を読み直してください。';
    }
  } finally { settingsSaving.value = false; }
}

function retireSubscription(): void {
  const old = subscription;
  subscription = undefined;
  if (old && socket()) void props.client.unwatchSummarySource(old, socket).catch(() => {});
}

async function refreshCached(id = subscription): Promise<void> {
  const current = source.value;
  if (!live() || !id || !current || generation.value) return;
  const request = ++cacheRequest;
  const selected = () => live() && subscription === id && cacheRequest === request;
  reading.value = true;
  problem.value = '';
  try {
    const expires = performance.now() + 4000;
    while (selected()) {
      try {
        const cached = await props.client.readConversationSummary(props.pane, current, selected);
        if (selected()) summary.value = cached;
        break;
      } catch (error) {
        if (!(error instanceof OperationError) || error.code !== 'capacity' || performance.now() >= expires) throw error;
        await new Promise(resolve => setTimeout(resolve, 300));
      }
    }
  } catch (error) {
    if (selected()) problem.value = describe(error);
  } finally {
    if (selected()) reading.value = false;
  }
}

async function subscribe(): Promise<void> {
  if (!live()) return;
  retireSubscription();
  generation.value?.abort();
  generation.value = undefined;
  cancelling.value = false;
  const id = crypto.randomUUID(), selected = () => live() && subscription === id;
  subscription = id;
  source.value = undefined;
  summary.value = null;
  reading.value = false;
  problem.value = '';
  sourceLoading.value = true;
  try {
    const found = await props.client.watchSummarySource(props.pane, id, selected);
    if (!selected()) return;
    source.value = found;
    if (found) await refreshCached(id);
  } catch (error) {
    if (selected()) problem.value = describe(error);
  } finally {
    if (selected()) sourceLoading.value = false;
  }
}

function sourceChanged(id: UUID): void {
  if (id === subscription && live()) void subscribe();
}
function ownsFocus(): boolean { return !!dialog.value?.contains(document.activeElement); }
defineExpose({ sourceChanged, settingsChanged, ownsFocus });

async function queryModels(): Promise<void> {
  if (!live()) return;
  const kind = settings.value.kind, request = ++modelRequest;
  const selected = () => live() && request === modelRequest && settings.value.kind === kind;
  modelLoading.value = true;
  settingsProblem.value = '';
  try {
    const found = await props.client.readSummaryModels(props.pane, kind, selected);
    if (selected()) catalog.value = found;
  } catch {
    if (selected()) settingsProblem.value = 'この機器のモデル候補を取得できませんでした。';
  } finally {
    if (selected()) modelLoading.value = false;
  }
}

function showSettings(): void {
  settingsOpen.value = !settingsOpen.value;
  if (settingsOpen.value) void queryModels();
}

function selectEngine(event: Event): void {
  editSettings();
  const kind = summaryEngine((event.target as HTMLSelectElement).value);
  settings.value = { kind, model: '', effort: '' };
  catalog.value = undefined;
  void queryModels();
}

function selectModel(event: Event): void {
  editSettings();
  settings.value.model = (event.target as HTMLInputElement).value;
  if (!availableEfforts.value.includes(settings.value.effort)) settings.value.effort = '';
}

async function generate(mode: 'update' | 'rebuild'): Promise<void> {
  const target = source.value, id = subscription;
  if (!live() || !target || !id || generation.value || reading.value || !settingsReady.value || !validGenerationSelection.value) return;
  const job = new AbortController();
  if (dialog.value?.contains(document.activeElement)) heading.value?.focus();
  generation.value = job;
  const selected = () => live() && subscription === id && generation.value === job;
  problem.value = '';
  try {
    const result = await props.client.generateConversationSummary(props.pane, target, generationSettings.value, mode,
      selected, job.signal, () => {
        cancelling.value = true;
        problem.value = '要約が時間内に完了しなかったため、取り消しています。';
      });
    if (selected()) summary.value = result;
  } catch (error) {
    if (selected()) problem.value = describe(error);
  } finally {
    if (selected()) {
      generation.value = undefined;
      cancelling.value = false;
    }
  }
}

function cancel(): void {
  if (dialog.value?.contains(document.activeElement)) heading.value?.focus();
  cancelling.value = true;
  generation.value?.abort();
}

function describe(error: unknown): string {
  const code = error instanceof OperationError ? error.code : '';
  return ({
    agent_cancelled: '要約を取り消しました。',
    summary_timeout: '要約が時間内に完了しませんでした。',
    agent_changed: '現在の会話が変わりました。',
    agent_not_found: '現在の会話を確認できませんでした。',
    capacity: '処理が混み合っています。もう一度お試しください。',
    invalid_request: 'エンジン、モデル、推論設定を確認してください。',
    outcome_unknown: '要約の確定を確認できませんでした。保存済みの要約を読み直せます。',
  } as Record<string, string>)[code] ?? '要約を取得できませんでした。接続とモデル設定を確認してください。';
}
function date(value: number): string {
  return new Date(value).toLocaleString();
}
function close(): void {
  if (!composing.value) emit('close');
}
function keyboard(event: KeyboardEvent): void {
  if (event.key !== 'Escape' || event.isComposing || composing.value || event.keyCode === 229) return;
  event.preventDefault();
  close();
}

onMounted(() => {
  dialog.value?.show();
  heading.value?.focus();
  void subscribe();
  if (!props.machine) void loadSettings();
});
onBeforeUnmount(() => {
  closed = true;
  generation.value?.abort();
  retireSubscription();
  dialog.value?.close();
});
</script>

<template>
  <dialog ref="dialog" class="extension-manager summary-dialog" aria-labelledby="conversation-summary-title"
    @cancel.prevent="close" @keydown="keyboard" @keydown.stop @keyup.stop @compositionstart="composing=true"
    @compositionend="composing=false" @paste.stop @copy.stop @cut.stop @wheel.stop>
    <div class="extension-header">
      <h2 id="conversation-summary-title" ref="heading" tabindex="-1">会話の要約</h2>
      <button type="button" class="quiet" @click="close">閉じる</button>
    </div>
    <p v-if="sourceLoading" role="status">現在の会話を確認しています。</p>
    <p v-else-if="source === null" role="status">このペインで報告された会話はありません。</p>
    <p v-else-if="source">{{ engineName(source.kind) }} · {{ source.session_id }}</p>
    <p v-if="source && !settingsOpen">{{ engineName(generationSettings.kind) }} · {{ generationSettings.model || 'CLIの既定モデル' }}
      · {{ generationSettings.effort || 'CLIの既定の推論設定' }}</p>
    <p v-if="problem" role="alert">{{ problem }}</p>
    <p v-if="reading && !sourceLoading" role="status">保存済みの要約を読んでいます。</p>
    <p v-if="generation" role="status">{{ cancelling ? '要約を取り消しています。' : '要約を作成しています。' }}</p>
    <div v-if="source" class="summary-actions">
      <button type="button" :disabled="!!generation || reading || !validGenerationSelection || !settingsReady" @click="generate('update')">
        {{ summary ? '要約を更新' : '要約を作成' }}
      </button>
      <button v-if="summary" type="button" :disabled="!!generation || reading || !validGenerationSelection || !settingsReady"
        @click="generate('rebuild')">履歴から再作成</button>
      <button v-if="generation" type="button" :disabled="cancelling" @click="cancel">要約を中止</button>
      <button type="button" class="quiet" :disabled="!!generation || reading" @click="refreshCached()">保存済みを読み直す</button>
      <button type="button" class="quiet" :aria-expanded="settingsOpen" @click="showSettings">モデル設定</button>
    </div>
    <fieldset v-if="settingsOpen && source" class="summary-settings" :disabled="settingsSaving || !settingsReady">
      <legend>要約に使うモデル</legend>
      <div class="summary-setting">
        <label for="summary-engine">エンジン</label>
        <select id="summary-engine" :value="settings.kind" @change="selectEngine">
          <option value="claude">Claude Code</option>
          <option value="codex">Codex</option>
          <option value="muse">Muse</option><option value="agy">Antigravity CLI</option><option value="copilot">Copilot CLI</option><option value="grok">Grok</option><option value="cursor">Cursor</option>
        </select>
      </div>
      <div class="summary-setting">
        <label for="summary-model">モデル</label>
        <input id="summary-model" :value="settings.model" list="summary-model-options" maxlength="200"
          placeholder="CLIの既定値" @input="selectModel">
        <datalist id="summary-model-options">
          <option v-for="model in catalog?.models" :key="model.id" :value="model.id">{{ model.label }}</option>
        </datalist>
      </div>
      <div class="summary-setting">
        <label for="summary-effort">推論</label>
        <select id="summary-effort" v-model="settings.effort" @change="editSettings">
          <option value="">CLIの既定値</option>
          <option v-if="unsupportedEffort" :value="settings.effort" disabled>{{ settings.effort }}（保存済み）</option>
          <option v-for="effort in availableEfforts" :key="effort" :value="effort">{{ effort }}</option>
        </select>
      </div>
      <label v-if="!machine"><input v-model="notificationSummary" type="checkbox" @change="editSettings"> 通知の要約を使う</label>
      <p v-if="!settingsReady" role="status">保存済みの設定を確認しています。</p>
      <p v-if="modelLoading" role="status">この機器のモデル候補を確認しています。</p>
      <p v-else-if="catalog" role="status">
        {{ catalog.source === 'cli' ? 'この機器のCLIから取得' : catalog.source === 'local-cache' ? 'この機器のローカルキャッシュ' : '候補を取得できませんでした' }}
        · {{ date(catalog.checked_at_ms) }}
      </p>
      <p v-if="unsupportedEffort" role="status">現在のモデルから推論設定を選び直してください。</p>
      <p v-if="settingsConflict" role="status">別の画面で設定が変更されました。編集中の内容を保持しています。</p>
      <button v-if="!machine && settingsConflict" type="button" @click="settingsDirty=false; settingsConflict=false; loadSettings()">現在の設定を読み直す</button>
      <p v-if="settingsProblem" role="status">{{ settingsProblem }}</p>
      <button type="button" class="quiet" :disabled="modelLoading" @click="queryModels">候補を再取得</button>
      <button type="button" :disabled="!validSelection || !settingsReady || settingsSaving || settingsConflict" @click="saveSettings">設定を保存</button>
    </fieldset>
    <button v-if="settingsOpen && source && !machine && !settingsReady" type="button" @click="loadSettings">設定を読み直す</button>
    <template v-if="summary">
      <p>{{ engineName(summary.kind) }} · {{ summary.model || 'CLIの既定モデル' }} · {{ date(summary.updated_at_ms) }}</p>
      <p v-if="summary.stale" role="status">要約の後に新しい会話があります。</p>
      <p v-if="summary.partial" role="status">会話の一部を省いた要約です。</p>
      <label>保存済みの要約 <textarea :value="summary.text" readonly rows="12" /></label>
    </template>
  </dialog>
</template>

<style scoped>
.summary-dialog {
  position: fixed;
  inset: auto 12px 12px auto;
  z-index: 10;
  margin: 0;
  width: min(680px, calc(100vw - 24px));
  max-height: calc(100dvh - 94px);
  overflow: auto;
  overflow-wrap: anywhere;
}
.summary-actions, .summary-settings { display: flex; flex-wrap: wrap; align-items: end; gap: 8px; }
.summary-settings { margin-top: 12px; }
.summary-setting { display: grid; gap: 4px; }
.summary-settings p { flex-basis: 100%; margin: 0; }
.summary-dialog textarea { display: block; width: 100%; resize: vertical; background: #1d1f2b; color: #f1f2f5; }
</style>
