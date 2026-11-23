<script lang="ts">
import type { GraphWorkspace } from '../agent-graph';
import type { GraphHistoryScope, GraphRun, GraphRunUpdate } from '../graph-history';
import type { GraphLinkPatch, GraphLinks } from '../graph-links';
import type { UUID } from '../protocol';

export interface GraphLinkConnection {
  request(current: () => boolean, patch?: GraphLinkPatch, sent?: () => void): Promise<GraphLinks>;
  terminals(current: () => boolean): Promise<GraphWorkspace[]>;
  history(link: UUID, current: () => boolean): Promise<GraphRun[]>;
  watch(current: () => boolean, deliver: (update: GraphRunUpdate) => void): () => void;
}
</script>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue';
import { OperationError } from '../client';
import GraphLinkHistory from './GraphLinkHistory.vue';
import {
  defaultGraphRule, graphLinkConfig, graphLinkKindName, graphLinkLimits, mergeGraphLink, sameGraphLink,
  type GraphLink, type GraphLinkConflict, type GraphLinkField, type GraphLinkKind,
  type GraphLinkOperation, type GraphRule,
} from '../graph-links';

const props = defineProps<{ connection: GraphLinkConnection; historyScope: GraphHistoryScope }>();
const emit = defineEmits<{ close: []; settings: [document: GraphLinks]; settingsStarted: []; invalidated: [] }>();
const heading = ref<HTMLElement>(), editor = ref<HTMLFormElement>(), confirmDialog = ref<HTMLDialogElement>();
const keepEditing = ref<HTMLButtonElement>(), addButton = ref<HTMLButtonElement>();
const snapshot = ref<GraphLinks>(), workspaces = shallowRef<GraphWorkspace[]>([]);
const busy = ref<'loading' | 'saving' | null>(null);
const settingsBusy = computed(() => busy.value !== null);
const problem = ref(''), status = ref('');
const conflicts = ref<GraphLinkConflict[]>([]);
const readable = ref(false);
const kindNames = graphLinkKindName;
const fieldNames: Record<GraphLinkField, string> = {
  kind: '種類', limit: '回数上限', on: '動く条件', prompt: '送る文面',
  output_lines: '出力行数', when_busy: '先が作業中の場合', mode: '監督役に任せること',
};
const valueNames: Readonly<Record<string, string>> = {
  done: '完了した', blocked: '承認待ちになった', wait: '手が空くまで待つ', skip: '見送る',
  notify: '知らせるだけ', delegate: '返答まで任せる', ...kindNames,
};

interface Draft {
  from: UUID;
  to: UUID;
  kind: GraphLinkKind;
  trigger: Omit<Extract<GraphRule, { kind: 'trigger' }>, 'output_lines'>;
  approval: Extract<GraphRule, { kind: 'approval' }>;
  passOutput: boolean;
  outputLines: number;
  limit: number;
}
type Confirmation =
  | { kind: 'remove'; link: GraphLink; opener: HTMLElement | null }
  | { kind: 'discard'; opener: HTMLElement | null };

const draft = ref<Draft>();
const baseline = ref<GraphLink>();
const confirmation = shallowRef<Confirmation>();
const historyId = ref<UUID>();
let draftOrigin: HTMLElement | null = null;
let historyOpener: HTMLElement | null = null;
let initial = '';
let live = true;
let generation = 0;
let dispatched = false;

const dirty = computed(() => !!draft.value && JSON.stringify(draft.value) !== initial);
const canChange = computed(() => readable.value && !busy.value);
const currentEdit = computed(() => snapshot.value?.links.find(link => link.id === baseline.value?.id));
const choices = computed(() => terminalChoices(workspaces.value));
const names = computed(() => new Map(choices.value.map(item => [item.id, item.label])));
const links = computed(() => snapshot.value?.links.filter(link => names.value.has(link.from) && names.value.has(link.to)) ?? []);
const historyLink = computed(() => links.value.find(link => link.id === historyId.value &&
  props.historyScope.includes(link.id)));

function terminalChoices(workspaces: readonly GraphWorkspace[]): { id: UUID; label: string }[] {
  return workspaces.flatMap(workspace => workspace.tabs.flatMap(tab =>
    tab.panes.filter(pane => pane.kind === 'terminal').map(pane => {
      const short = pane.pane_id.slice(0, 8);
      const label = pane.label ? `${pane.label} (${short})` : short;
      const workspaceName = workspace.label || workspace.workspace_id.slice(0, 8);
      const tabName = tab.label || tab.tab_id.slice(0, 8);
      return { id: pane.pane_id, label: `${workspaceName} / ${tabName} / ${label}` };
    }),
  ));
}

function caption(id: UUID): string {
  return names.value.get(id) ?? id.slice(0, 8);
}

function focus(target?: HTMLElement | null): void {
  void nextTick(() => {
    if (!live) return;
    if (target?.isConnected && target.getClientRects().length && !target.matches(':disabled')) target.focus();
    else heading.value?.focus();
  });
}

function focusEditor(): void {
  void nextTick(() => {
    if (live) editor.value?.querySelector<HTMLElement>('select:not(:disabled), input:not(:disabled), textarea:not(:disabled)')?.focus();
  });
}

function resetFeedback(): void {
  problem.value = '';
  status.value = '';
  conflicts.value = [];
}

function errorText(error: unknown): string {
  if (!(error instanceof OperationError)) return '線の設定を取得または保存できませんでした。更新してください。';
  switch (error.code) {
    case 'revision_conflict':
      return 'ほかの画面で設定が変わりました。更新してから確認してください。';
    case 'outcome_unknown':
      return '保存結果を確認できませんでした。「線を更新」で現在の設定を確認してください。';
    case 'capacity':
    case 'busy':
      return '線の管理が混み合っています。更新してください。';
    case 'invalid_request':
      return '線の相手、種類、設定を確認してください。';
    case 'not_found':
      return 'ほかの画面で線が削除されました。';
    default:
      return '線の設定を取得または保存できませんでした。更新してください。';
  }
}

function newGeneration(): () => boolean {
  const mine = ++generation;
  return () => live && generation === mine;
}

function adoptPassiveSettings(document: GraphLinks): void {
  if (live && !settingsBusy.value && (!snapshot.value || document.revision >= snapshot.value.revision)) {
    snapshot.value = document;
  }
}

async function reload(): Promise<void> {
  if (busy.value || !live) return;
  const current = newGeneration();
  resetFeedback();
  busy.value = 'loading';
  emit('settingsStarted');
  readable.value = false;
  try {
    const latest = await props.connection.request(current);
    if (!current()) return;
    const terminals = await props.connection.terminals(current);
    if (current()) {
      snapshot.value = latest;
      workspaces.value = terminals;
      readable.value = true;
      emit('settings', latest);
    }
  } catch (error) {
    if (current()) {
      problem.value = errorText(error);
      emit('invalidated');
    }
  } finally {
    if (current()) busy.value = null;
  }
}

function edit(link?: GraphLink, opener?: EventTarget | null): void {
  if (!canChange.value || confirmation.value) return;
  resetFeedback();
  draftOrigin = opener instanceof HTMLElement ? opener : null;
  setDraft(link);
}

function setDraft(link?: GraphLink): void {
  baseline.value = link;
  const trigger = link?.rule.kind === 'trigger' ? link.rule : defaultGraphRule('trigger');
  const approval = link?.rule.kind === 'approval' ? link.rule : defaultGraphRule('approval');
  const { output_lines, ...triggerFields } = trigger;
  draft.value = {
    from: link?.from ?? choices.value[0]?.id ?? '',
    to: link?.to ?? choices.value[1]?.id ?? '',
    kind: link?.rule.kind ?? 'trigger',
    trigger: triggerFields,
    approval: { ...approval },
    passOutput: output_lines !== null,
    outputLines: output_lines ?? 80,
    limit: link?.limit ?? 10,
  };
  initial = JSON.stringify(draft.value);
  focusEditor();
}

function adoptCurrent(): void {
  const link = currentEdit.value;
  if (!link || !canChange.value) return;
  resetFeedback();
  setDraft(link);
}

function stopEditing(): void {
  draft.value = undefined;
  baseline.value = undefined;
  conflicts.value = [];
  focus(draftOrigin ?? addButton.value);
  draftOrigin = null;
}

async function confirm(value: Confirmation): Promise<void> {
  confirmation.value = value;
  await nextTick();
  if (!live || confirmation.value !== value) return;
  if (!confirmDialog.value?.open) confirmDialog.value?.showModal();
  keepEditing.value?.focus();
}

function dismissConfirmation(restore: boolean): Confirmation | undefined {
  const value = confirmation.value;
  confirmDialog.value?.close();
  confirmation.value = undefined;
  if (restore) {
    if (value?.kind === 'discard') focusEditor();
    else focus(value?.opener);
  }
  return value;
}

function cancelEditing(): void {
  if (busy.value) return;
  if (dirty.value) {
    void confirm({ kind: 'discard', opener: draftOrigin });
  } else {
    resetFeedback();
    stopEditing();
  }
}

function requestClose(): void {
  if (confirmation.value) {
    dismissConfirmation(true);
  } else if (draft.value && (busy.value !== 'saving' || !dispatched)) {
    if (busy.value) {
      newGeneration();
      busy.value = null;
    }
    cancelEditing();
  } else {
    live = false;
    emit('close');
  }
}

type Plan =
  | { op: GraphLinkOperation }
  | { message: string; fields?: GraphLinkConflict[] }
  | { unchanged: true };

async function update(
  prepare: (latest: GraphLinks, current: () => boolean) => Plan | Promise<Plan>,
  completed: () => void = () => {},
): Promise<void> {
  if (!canChange.value || !live) return;
  const current = newGeneration();
  resetFeedback();
  busy.value = 'saving';
  emit('settingsStarted');
  dispatched = false;
  try {
    const latest = await props.connection.request(current);
    if (!current()) return;
    snapshot.value = latest;
    emit('settings', latest);
    const action = await prepare(latest, current);
    if (!current()) return;
    if ('message' in action) {
      problem.value = action.message;
      conflicts.value = action.fields ?? [];
      return;
    }
    if ('op' in action) {
      const result = await props.connection.request(current,
        { base_revision: latest.revision, operations: [action.op] }, () => { dispatched = true; });
      if (!current()) return;
      snapshot.value = result;
      emit('settings', result);
      status.value = '線の設定を保存しました。';
    } else {
      status.value = '現在の設定と一致しています。';
    }
    completed();
  } catch (error) {
    if (current()) {
      if (!dispatched || error instanceof OperationError &&
        (error.code === 'outcome_unknown' || error.code === 'revision_conflict')) {
        readable.value = false;
        emit('invalidated');
      }
      problem.value = errorText(error);
    }
  } finally {
    if (current()) busy.value = null;
  }
}

function saveDraft(): void {
  const form = draft.value;
  if (!form || !canChange.value) return;
  const base = baseline.value;
  let config;
  try {
    const rule = form.kind === 'trigger'
      ? { ...form.trigger, output_lines: form.passOutput ? form.outputLines : null }
      : form.kind === 'approval' ? form.approval : { kind: 'supervise' };
    config = graphLinkConfig({ rule, limit: form.limit });
  } catch {
    problem.value = '文面と数値の範囲を確認してください。';
    return;
  }
  const { from, to } = form;
  if (!from || !to || from === to) {
    problem.value = '異なる二つの端末を選んでください。';
    return;
  }
  void update(async (latest, current) => {
    if (base) {
      const match = latest.links.find(link => link.id === base.id);
      if (!match) return { message: 'ほかの画面で線が削除されました。' };
      const merged = mergeGraphLink(base, config, match);
      if (merged.kind === 'conflict') {
        return { message: 'ほかの画面の設定と競合しました。最新値を確認してください。', fields: merged.fields };
      }
      if (merged.kind === 'unchanged') return { unchanged: true };
      return { op: { op: 'edit', id: base.id, ...merged.config } };
    }
    const terminals = await props.connection.terminals(current);
    if (!current()) return { unchanged: true };
    workspaces.value = terminals;
    if (!names.value.has(from) || !names.value.has(to)) {
      return { message: '端末が閉じられました。現在の候補から選び直してください。' };
    }
    const sameRole = latest.links.filter(link => link.from === from && link.rule.kind === config.rule.kind);
    if (sameRole.some(link => link.to === to)) return { message: '同じ方向・種類の線が既にあります。' };
    if (config.rule.kind !== 'trigger' && sameRole.length) return { message: 'この元の端末には同じ種類の線が既にあります。' };
    return { op: { op: 'add', from, to, ...config } };
  }, stopEditing);
}

function changePause(paused: boolean, link?: GraphLink): void {
  void update((latest) => {
    if (!link) {
      return latest.paused === paused ? { unchanged: true } : { op: { op: 'pause_all', paused } };
    }
    const match = latest.links.find(row => row.id === link.id);
    if (!match) return { message: 'ほかの画面で線が削除されました。' };
    return match.paused === paused ? { unchanged: true } : { op: { op: 'pause_link', id: link.id, paused } };
  });
}

function applyConfirmation(): void {
  const value = dismissConfirmation(false);
  if (value?.kind === 'discard') {
    resetFeedback();
    stopEditing();
  } else if (value?.kind === 'remove') {
    focus(value.opener);
    void update(latest => {
      const match = latest.links.find(link => link.id === value.link.id);
      if (!match) return { message: 'ほかの画面で線が削除されました。' };
      if (!sameGraphLink(value.link, match)) return { message: '確認中に線が変更されました。最新の設定を確認してください。' };
      return { op: { op: 'remove', id: match.id } };
    }, () => focus(addButton.value));
  }
}

function latestText(field: GraphLinkConflict): string | number {
  if (field.latest === null) return '受け渡しなし';
  if (field.field === 'prompt' || typeof field.latest !== 'string') return field.latest;
  return valueNames[field.latest] ?? field.latest;
}

function showHistory(link: UUID, opener: EventTarget | null): void {
  if (historyId.value === link) {
    closeHistory();
    return;
  }
  historyOpener = opener instanceof HTMLElement ? opener : null;
  historyId.value = link;
}

function closeHistory(): void {
  historyId.value = undefined;
  focus(historyOpener);
  historyOpener = null;
}

function readHistory(link: UUID, current: () => boolean): Promise<GraphRun[]> {
  return props.connection.history(link, () => current() && historyLink.value?.id === link);
}

defineExpose({ requestClose, reload, settingsBusy, adoptPassiveSettings });
onMounted(() => {
  heading.value?.focus();
  void reload();
});
onBeforeUnmount(() => { live = false; });
</script>

<template>
  <section class="graph-link-panel" aria-labelledby="graph-links-heading">
    <header class="links-heading">
      <h3 id="graph-links-heading" ref="heading" tabindex="-1">線の管理</h3>
      <button type="button" class="quiet" @click="requestClose">線の管理を閉じる</button>
    </header>
    <p v-if="problem" role="alert">{{ problem }}</p>
    <p v-if="busy || status" role="status">{{ busy === 'loading' ? '線の設定を読み込み中' : busy === 'saving' ? '線の設定を確認・保存中' : status }}</p>
    <div class="link-actions">
      <button type="button" :disabled="!!busy" @click="reload">線を更新</button>
      <button ref="addButton" type="button" :disabled="!canChange || !!draft || choices.length < 2" @click="edit(undefined, $event.currentTarget)">線を追加</button>
      <button v-if="snapshot" type="button" :disabled="!canChange || !!draft" @click="changePause(!snapshot.paused)">{{ snapshot.paused ? '全体を再開' : '全体を一時停止' }}</button>
      <span v-if="snapshot?.paused">全体一時停止中</span>
    </div>

    <form v-if="draft" ref="editor" class="graph-link-editor" novalidate @submit.prevent="saveDraft">
      <h4>{{ baseline ? '線の設定' : '新しい線' }}</h4>
      <fieldset :disabled="!!busy">
        <label>元の端末
          <select v-model="draft.from" :disabled="!!baseline">
            <option v-for="item in choices" :key="item.id" :value="item.id">{{ item.label }}</option>
          </select>
        </label>
        <label>先の端末
          <select v-model="draft.to" :disabled="!!baseline">
            <option v-for="item in choices" :key="item.id" :value="item.id">{{ item.label }}</option>
          </select>
        </label>
        <label>線の種類
          <select v-model="draft.kind" :disabled="!!baseline">
            <option v-for="(name, kind) in kindNames" :key="kind" :value="kind">{{ name }}</option>
          </select>
        </label>
        <label>回数上限 <input v-model.number="draft.limit" type="number" min="1" :max="graphLinkLimits.executions" step="1"></label>
        <template v-if="draft.kind === 'trigger'">
          <label>動く条件 <select v-model="draft.trigger.on"><option value="done">完了した</option><option value="blocked">承認待ちになった</option></select></label>
          <label class="link-prompt">送る文面 <textarea v-model="draft.trigger.prompt" rows="4"></textarea></label>
          <label><input type="checkbox" v-model="draft.passOutput">出力を受け渡す</label>
          <label v-if="draft.passOutput">出力行数 <input v-model.number="draft.outputLines" type="number" min="1" :max="graphLinkLimits.lines" step="1"></label>
          <label>先が作業中の場合 <select v-model="draft.trigger.when_busy"><option value="wait">手が空くまで待つ</option><option value="skip">見送る</option></select></label>
        </template>
        <template v-if="draft.kind === 'approval'">
          <label>監督役に任せること <select v-model="draft.approval.mode"><option value="notify">知らせるだけ</option><option value="delegate">返答まで任せる</option></select></label>
          <p v-if="draft.approval.mode === 'delegate'">監督役が、配下の現在の承認待ちを確定または取り消します。</p>
          <label>出力行数 <input v-model.number="draft.approval.output_lines" type="number" min="1" :max="graphLinkLimits.lines" step="1"></label>
        </template>
      </fieldset>
      <ul v-if="conflicts.length" class="latest-values" aria-label="競合した項目の最新値">
        <li v-for="field in conflicts" :key="field.field">{{ fieldNames[field.field] }}の最新値 <strong>{{ latestText(field) }}</strong></li>
      </ul>
      <div class="link-actions">
        <button type="submit" :disabled="!canChange">線を保存</button>
        <button v-if="baseline && currentEdit && !sameGraphLink(baseline, currentEdit)" type="button" class="quiet"
          :disabled="!canChange" @click="adoptCurrent">最新の設定を使う</button>
        <button type="button" class="quiet" :disabled="!!busy" @click="cancelEditing">編集を取り消す</button>
      </div>
    </form>

    <p v-if="snapshot && !links.length">線がありません。</p>
    <ul v-else-if="snapshot" class="graph-link-list" aria-label="現在の線">
      <li v-for="link in links" :key="link.id" :data-graph-link="link.id">
        <strong>{{ caption(link.from) }} → {{ caption(link.to) }}</strong>
        <span>{{ kindNames[link.rule.kind] }} · 上限 {{ link.limit }} 回<span v-if="link.paused"> · 一時停止中</span></span>
        <div class="link-actions">
          <button type="button" :disabled="!canChange || !!draft" :aria-expanded="historyId === link.id"
            @click="showHistory(link.id, $event.currentTarget)">履歴</button>
          <button type="button" :disabled="!canChange || !!draft" @click="edit(link, $event.currentTarget)">編集</button>
          <button type="button" :disabled="!canChange || !!draft" @click="changePause(!link.paused, link)">{{ link.paused ? '再開' : '一時停止' }}</button>
          <button type="button" class="danger quiet" :disabled="!canChange || !!draft" @click="confirm({kind:'remove',link,opener:$event.currentTarget as HTMLElement})">削除</button>
        </div>
      </li>
    </ul>
    <GraphLinkHistory v-if="historyLink" :key="historyLink.id" :link="historyLink.id"
      :label="`${caption(historyLink.from)} → ${caption(historyLink.to)}`" :request="readHistory"
      :scope="historyScope" @close="closeHistory" />
    <dialog v-if="confirmation" ref="confirmDialog" class="graph-link-confirm" aria-labelledby="graph-link-confirm-title"
      @cancel.stop.prevent="dismissConfirmation(true)">
      <h4 id="graph-link-confirm-title">{{ confirmation.kind === 'remove' ? '線を削除しますか？' : '変更を破棄しますか？' }}</h4>
      <template v-if="confirmation.kind === 'remove'">
        <p>{{ caption(confirmation.link.from) }} → {{ caption(confirmation.link.to) }}</p>
        <p>{{ kindNames[confirmation.link.rule.kind] }} · 上限 {{ confirmation.link.limit }} 回<span v-if="confirmation.link.paused"> · 一時停止中</span></p>
      </template>
      <div class="link-actions">
        <button ref="keepEditing" type="button" @click="dismissConfirmation(true)">戻る</button>
        <button type="button" class="danger" @click="applyConfirmation">{{ confirmation.kind === 'remove' ? '線を削除する' : '変更を破棄する' }}</button>
      </div>
    </dialog>
  </section>
</template>

<style scoped>
.graph-link-panel { border: 1px solid currentColor; border-radius: .5rem; margin: 0 0 .75rem; padding: .75rem; }
.links-heading, .link-actions { display: flex; flex-wrap: wrap; align-items: center; gap: .5rem; }
.links-heading { justify-content: space-between; margin-bottom: .5rem; }
.links-heading h3, .graph-link-editor h4 { margin: 0; }
.graph-link-list { display: grid; gap: .5rem; list-style: none; margin: .75rem 0 0; padding: 0; }
.graph-link-list li { display: grid; gap: .35rem; border-top: 1px solid currentColor; padding-top: .5rem; overflow-wrap: anywhere; }
.graph-link-editor { display: grid; gap: .65rem; padding: .75rem 0; }
.graph-link-editor fieldset {
  border: 0;
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(12rem, 100%), 1fr));
  gap: .5rem;
  margin: 0;
  min-width: 0;
  padding: 0;
}
.graph-link-editor label { display: flex; flex-wrap: wrap; align-items: center; gap: .35rem; min-width: 0; }
.graph-link-editor select, .graph-link-editor input, .graph-link-editor textarea { max-width: 100%; }
.link-prompt { grid-column: 1 / -1; }
.link-prompt textarea { width: 100%; }
.latest-values { margin: 0; overflow-wrap: anywhere; }
.graph-link-confirm { width: min(30rem, calc(100vw - 2rem)); }
</style>
