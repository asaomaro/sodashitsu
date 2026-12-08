<script setup lang="ts">
import type { ReportRef } from "../../../../../src/session-tools";
import { computed, inject, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import {
  SubagentConversationControl,
  subagentControlMessage,
  type SubagentControlSnapshot,
  subagentModelLabel,
  subagentTerminalLabel,
  paneNameOf,
} from "@sodashitsu/client-core";
import type { SubagentHistoryItem } from "@sodashitsu/protocol";
import SubagentList from "./SubagentList.vue";
import SubagentHistoryList from "./SubagentHistoryList.vue";
import { childRequestId } from "../conversation/childRequestId.js";
import { NativeCompositionKey, TerminalRegistryKey } from "../injection.js";
import { NativeChildControl } from "../../../../../candidate/native-child-control";
import { useChildConversationStore } from "../store/childConversation.js";
import { useSessionStore } from "../store/session.js";
import { useViewStore } from "../store/view.js";
import SubagentUsagePanel from "./SubagentUsagePanel.vue";
import SubagentTranscriptWindow from "./graph/SubagentTranscriptWindow.vue";
const capabilities = { history: true, usage: true, direct: true } as const;
const store = useChildConversationStore(),
  session = useSessionStore(),
  view = useViewStore(),
  registry = inject(TerminalRegistryKey, null),
  native = inject(NativeCompositionKey, null);
const target = computed(() => store.target),
  root = ref<HTMLElement | null>(null);
const pane = computed(() => (target.value ? session.panes.get(target.value.paneId) : undefined));
const child = computed(() =>
  pane.value?.agent?.subagents?.items.find((c) => c.id === target.value?.agentId),
);
const selectedChild = computed(() => target.value?.historical ?? child.value);
const model = computed(() =>
  selectedChild.value ? subagentModelLabel(selectedChild.value) : undefined,
);
const showChildren = ref(false),
  historyOpen = ref(false);
const parentName = computed(() =>
  pane.value ? paneNameOf(pane.value) : (target.value?.parentName ?? ""),
);
const position = ref({ x: 0, y: 0 });
let grip: { x: number; y: number; ox: number; oy: number } | null = null;
function drag(e: PointerEvent): void {
  if ((e.target as HTMLElement).closest("button")) return;
  grip = { x: e.clientX, y: e.clientY, ox: position.value.x, oy: position.value.y };
  (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
}
function move(e: PointerEvent): void {
  if (grip)
    position.value = {
      x: Math.max(
        -window.innerWidth * 0.4,
        Math.min(window.innerWidth * 0.4, grip.ox + e.clientX - grip.x),
      ),
      y: Math.max(
        -window.innerHeight * 0.1,
        Math.min(window.innerHeight * 0.6, grip.oy + e.clientY - grip.y),
      ),
    };
}
const draft = ref(""),
  compose = ref(false),
  busy = ref(false),
  note = ref("");
const childDraft = ref("");
const controlState = ref<SubagentControlSnapshot | null>(null);
let control: SubagentConversationControl | null = null;
const pending = computed(() => busy.value || controlState.value?.sending === true);
const direct = computed(
  () => !target.value?.historical && controlState.value?.capability?.mode === "direct" && !controlState.value.deliveryUnknown,
);
const controlNote = computed(() =>
  !['claude','codex'].includes(pane.value?.agent?.kind ?? '') ? "この子の記録は閲覧専用です。" : !capabilities.direct ? "子への直接送信はまだ利用できません。親への依頼は下書きから送れます。" : target.value?.historical
    ? "終了した子の記録を表示しています。子へ直接送信せず、親へ依頼できます。"
    : !promptOwner.value
      ? "この子への接続がありません。親へ依頼できます。"
      : controlState.value
      ? subagentControlMessage(controlState.value)
      : "子の接続情報を確認しています…",
);
let generation = 0;
const promptOwner = shallowRef<ReturnType<NonNullable<typeof native>["parentPromptTarget"]>>(null);
const removePromptListener = native?.onReportedSessionChanged(paneId => {
  if (paneId === target.value?.paneId && promptOwner.value && !promptOwner.value.current()) promptOwner.value = null;
});
const currentScope = computed(() => (target.value ? store.scope(target.value.paneId) : null));
watch(
  [target, currentScope],
  () => {
    if (target.value && currentScope.value !== target.value.scope) {
      store.close();
      return;
    }
    const g = ++generation;
    control?.dispose();
    control = null;
    controlState.value = null;
    childDraft.value = "";
    showChildren.value = false;
    position.value = { x: 0, y: 0 };
    grip = null;
    draft.value = "";
    compose.value = false;
    busy.value = false;
    note.value = "";
    const t = target.value;
    promptOwner.value = t?.reportRevision && native ? native.parentPromptTarget(t.paneId,t.reportRevision,t.historySource) : null;
    if (capabilities.direct && t && native && !t.historical && ['claude','codex'].includes(pane.value?.agent?.kind ?? '')) {
      const port = new NativeChildControl(native, t.paneId, t.agentId, t.reportRevision);
      control = new SubagentConversationControl(
        port,
        () => (generation === g && target.value === t && port.current() ? store.scope(t.paneId) : null),
        (state) => {
          if (generation === g) controlState.value = state;
        },
        childRequestId,
        () => document.visibilityState !== "hidden" && !showChildren.value,
      );
      control.start();
    }
  },
  { flush: "sync", immediate: true },
);
let opener: HTMLElement | null = null;
watch(target, async (t, previous) => {
  if (!t) { opener = null; return; }
  if (!previous) opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const focused = document.activeElement;
  await nextTick();
  if (target.value === t && document.activeElement === focused) root.value?.focus();
}, { immediate: true });
function close(): void {
  const t = target.value, previous = opener;
  const closingRoot = root.value, screen = view.screen, tabId = view.tabId;
  const owned = !!closingRoot?.contains(document.activeElement);
  store.close();
  if (!t || !owned) return;
  void nextTick(() => {
    if (target.value || view.screen !== screen || view.tabId !== tabId || view.focusedPaneId !== t.paneId || store.scope(t.paneId) !== t.scope) return;
    const focused = document.activeElement;
    if (focused && focused !== document.body && focused !== previous && !closingRoot?.contains(focused)) return;
    if (previous?.isConnected && previous !== document.body && previous.getClientRects().length > 0) previous.focus();
    else if (view.screen === "base" && session.panes.get(t.paneId)?.tabId === view.tabId) registry?.focus(t.paneId);
  });
}
function onEscape(): void {
  if (showChildren.value) showChildren.value = false;
  else close();
}
function openHistoryChild(item: SubagentHistoryItem, source: ReportRef): void {
  if (target.value) store.openHistorical(target.value.paneId, item, source);
}
function visible(): void {
  if (document.visibilityState !== "hidden") void control?.refresh();
}
onMounted(() => document.addEventListener("visibilitychange", visible));
onBeforeUnmount(() => {
  generation++;
  control?.dispose();
  removePromptListener?.();
  document.removeEventListener("visibilitychange", visible);
});
async function sendChild(): Promise<void> {
  const t = target.value,
    c = control,
    g = generation,
    text = childDraft.value;
  if (!t || !c || pending.value || !direct.value) return;
  const result = await c.send(
    text,
    () =>
      generation === g &&
      control === c &&
      target.value === t &&
      childDraft.value === text &&
      !busy.value,
  );
  if (result?.status === "accepted" && generation === g && childDraft.value === text)
    childDraft.value = "";
}
const parentExpectation = computed(() => {
  const p = pane.value,
    a = p?.agent,
    t = p ? session.tabs.get(p.tabId) : undefined,
    w = t ? session.workspaces.get(t.workspaceId) : undefined;
  return p && a && a.name && w?.projectDir
    ? {
        paneId: p.id,
        instanceId: a.instanceId,
        tabId: p.tabId,
        projectDir: w.projectDir,
        name: a.name,
      }
    : null;
});
const canRequestParentDraft = computed(() => {
  const t=target.value, owner=promptOwner.value, expect=parentExpectation.value;
  return !!t && !!native && !!owner && owner.current() && !!expect && owner.pane.pane_id===expect.paneId && owner.agent===expect.instanceId && currentScope.value===t.scope && pane.value?.agent?.state !== 'blocked';
});
function prepareParent(): void {
  if (!canRequestParentDraft.value || !target.value || pending.value) return;
  compose.value = true;
  note.value = "";
  if (!draft.value)
    draft.value = `サブエージェント「${target.value.childName.replace(/[\u0000-\u001f\u007f-\u009f\u2028\u2029\u202a-\u202e\u2066-\u2069]/g, "")}」への依頼:\n${childDraft.value}`;
}
async function sendParent(): Promise<void> {
  const t=target.value, expect=parentExpectation.value, owner=promptOwner.value, g=generation, text=draft.value;
  if(!t || !expect || !owner || !native || pending.value || !text.trim() || !canRequestParentDraft.value)return;
  const current=()=>generation===g && target.value===t && promptOwner.value===owner && owner.current() && currentScope.value===t.scope &&
    parentExpectation.value?.instanceId===expect.instanceId && parentExpectation.value?.tabId===expect.tabId &&
    parentExpectation.value?.projectDir===expect.projectDir && parentExpectation.value?.name===expect.name && pane.value?.agent?.state!=='blocked';
  busy.value=true;note.value='';let sent=false;
  try {
    const result=await native.client.checkedParentPrompt({...owner.pane,agent_id:owner.agent,source:owner.source,tab_id:expect.tabId,project_dir:expect.projectDir,name:expect.name},text,()=>current() && draft.value===text,()=>{sent=true;});
    if(!current())return;
    if(result==='written') {
      if(current() && draft.value===text)draft.value='';
      note.value='親への送信を受け付けました。子への直接送信ではありません。';
    } else if(result==='partial'||result==='unknown') note.value='親への送信結果を確認できません。端末を確認してください。';
    else note.value='親へ送信できませんでした。宛先・状態を確認してください。';
  } catch(error) {
    if(current()) note.value=sent && (error as {code?:string})?.code==='outcome_unknown' ? '親への送信結果を確認できません。端末を確認してください。' : '親へ送信できませんでした。宛先・状態を確認してください。';
  } finally {if(g===generation)busy.value=false;}
}

</script>
<template>
  <section
    v-if="target"
    ref="root"
    class="child-conversation"
    role="dialog"
    aria-label="サブエージェントの会話"
    tabindex="-1"
    :style="{ transform: `translate(${position.x}px,${position.y}px)` }"
    @keydown.esc.stop.prevent="onEscape"
  >
    <header
      @pointerdown="drag"
      @pointermove="move"
      @pointerup="grip = null"
      @pointercancel="grip = null"
    >
      <strong :title="target.childName">{{ target.childName }}</strong
      ><button data-assistant-feature :disabled="pending" @click="showChildren = !showChildren">
        子の一覧・終了履歴</button
      ><button data-assistant-feature aria-label="子の会話を閉じる" @click="close">
        ×
      </button>
    </header>
    <p v-if="target.historical" class="child-meta">
      終了履歴 · {{ subagentTerminalLabel(target.historical.terminalStatus) }}
    </p>
    <p class="child-meta">
      親: {{ parentName }} · 子: {{ target.childName }}<span v-if="model"> · {{ model }}</span>
    </p>
    <div v-if="showChildren" class="child-history" aria-label="親の子一覧">
      <SubagentList :subagents="pane?.agent?.subagents"
        ><template #selection="{ item }"
          ><button data-assistant-feature :disabled="!item.canRequestTranscript && !item.canRequestUsage" @click="store.open(target.paneId, item.id)">
            {{ item.description || item.type || "子" }}の会話を開く
          </button></template
        ></SubagentList
      >
      <button
        data-assistant-feature
        :disabled="!capabilities.history || pane?.agent?.canRequestChildHistory !== true"
        :aria-expanded="historyOpen"
        @click="historyOpen = !historyOpen"
      >
        終了した子
      </button>
      <SubagentHistoryList v-if="capabilities.history && pane?.agent?.canRequestChildHistory === true && historyOpen" :pane-id="target.paneId" @select="openHistoryChild" />
    </div>
    <div v-show="!showChildren" class="child-history">
      <SubagentTranscriptWindow
        v-if="
          target.readable && !!target.reportRevision
        "
        :key="`${target.scope}:${target.agentId}:${target.historical?.entryId ?? 'current'}`"
        inline
        bare
        :pane-id="target.paneId"
        :agent-id="target.agentId"
        :report-revision="target.reportRevision"
        :history-source="target.historySource"
        :history-entry-id="target.historical?.entryId"
        :active="!showChildren"
        :parent-name="parentName"
        :title="target.childName"
        @close="close"
      />
      <p v-else role="status">この子の会話記録は未取得です。</p>
    </div>
    <footer v-show="!showChildren">
      <SubagentUsagePanel
        v-if="capabilities.usage && target.usageReadable"
        :key="`${target.scope}:${target.agentId}:${target.historical?.entryId ?? 'current'}:usage`"
        :pane-id="target.paneId"
        :agent-id="target.agentId"
        :report-revision="target.reportRevision"
        :initial-started-at="target.startedAt"
        :history-source="target.historySource"
        :active="!showChildren"
        v-bind="target.historical ? { historyEntryId: target.historical.entryId } : {}"
      />
      <p role="status">{{ controlNote }}</p>
      <form v-if="direct || childDraft" data-child-compose @submit.prevent="sendChild">
        <label
          >送信先: 子「{{ target.childName }}」<textarea
            v-model="childDraft"
            aria-label="子へのメッセージ"
            maxlength="16384"
            :readonly="!direct"
            :disabled="pending"
          />
        </label>
        <button data-assistant-action :disabled="pending || !direct || !childDraft.trim()">
          子へ送信
        </button>
      </form>
      <button data-assistant-feature :disabled="!canRequestParentDraft || pending" @click="prepareParent">
        親へ依頼する下書き
      </button>
      <form v-if="compose" @submit.prevent="sendParent">
        <label
          >送信先: 親「{{ parentName }}」<textarea
            v-model="draft"
            aria-label="親への依頼の下書き"
            :disabled="pending"
          />
        </label>
        <button
          data-assistant-action
          :disabled="
            pending || !draft.trim() || !canRequestParentDraft
          "
        >
          {{ busy ? "送信中…" : "親へ送信" }}
        </button>
      </form>
      <p v-if="note" role="status">{{ note }}</p>
    </footer>
  </section>
</template>
<style scoped>
.child-conversation {
  position: fixed;
  top: 8vh;
  left: 12vw;
  width: 76vw;
  height: 78vh;
  min-width: min(320px, 90vw);
  min-height: 260px;
  max-width: 94vw;
  max-height: 90vh;
  resize: both;
  overflow: hidden;
  display: flex;
  flex-direction: column;
  z-index: 135;
  padding: 8px;
  box-sizing: border-box;
  background: var(--soda-menu-bg);
  color: var(--soda-fg);
  border: 1px solid var(--soda-menu-border);
  border-radius: var(--soda-shape-radius-m, 8px);
  box-shadow: 0 8px 32px #0006;
  font-size: 14px;
}
header strong {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  flex: 1;
}
header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  cursor: move;
  touch-action: none;
}
.child-meta {
  max-height: 3em;
  overflow: auto;
  flex-shrink: 0;
  margin: 6px 0;
  overflow-wrap: anywhere;
}
.child-history {
  flex: 1;
  min-height: 0;
  overflow: auto;
}
footer {
  flex: none;
  max-height: 40%;
  overflow: auto;
}
footer p {
  margin: 5px 0;
}
button {
  font: inherit;
  color: inherit;
  cursor: pointer;
}
textarea {
  display: block;
  box-sizing: border-box;
  width: 100%;
  min-height: 64px;
  background: var(--soda-bg);
  color: var(--soda-fg);
  border: 1px solid var(--soda-menu-border);
  font: inherit;
}
@media (max-width: 600px) {
  .child-conversation {
    left: 3vw;
    top: 5vh;
    width: 94vw;
    height: 90vh;
  }
}
</style>
