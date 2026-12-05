<script setup lang="ts">
/**
 * グラフの上の、サブエージェントの記録を**読むだけの窓**（20261008-graph-first の PR6c・AC-U4）。端末の窓（`GraphTerminalWindow`）と同じ見た目の枠（見出しをつかんで動かす・縁で大きさを変える・［×］）。
 * 端末の窓は端末・窓の記憶・3 つの上限に結びついていて、枠だけを借りられない（守りの領域を変えずに済ませるため、同じ見た目の部品を別に持つ）。**端末の窓の数（3 つ）には数えない**——この窓は同時に 1 つで、別の小さなノードを開けば入れ替わる。
 *
 * - 入力はできない（「この記録の窓は閲覧専用です」と常に出す）。`agent.subagent_transcript` を 1.5 秒ごとに呼び、続きを下に足す（見ている画面の下端にいるときだけ、自動で追う）。
 * - **中身は文字として出す**（`{{ }}` だけ。`v-html`・リンクにしない・画像を読まない）。道具の結果は折りたたみ（先頭だけ）。
 * - 窓が見えている間（このコンポーネントが居て、ブラウザのタブが隠れていない間）だけ読む。サブエージェントが終わっても、窓を閉じるまで読める（サーバが、窓を開いたときに報告されていたものは許す）。
 * - 場所は送らない（pane の id・サブエージェントの id・続きの位置だけ）。読めない理由はサーバの固定の文をそのまま出す。
 * - `Esc` で閉じる（`closed`）。キーは、この窓の外（グラフ画面のズーム・ノードの操作）へ渡さない。色は `--soda-*`、角・影・高さは様式のトークン。
 */
import { computed, inject, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { AgentSubagentTranscriptResult, SubagentTranscriptEntry } from "@sodashitsu/protocol";
import { NativeCompositionKey } from "../../injection.js";
import { NativeChildTranscript } from "../../../../../../candidate/native-child-transcript";
import type { ChildPage } from "../../../../../../src/child-transcript";
import type { ReportRef } from "../../../../../../src/session-tools";
import type { ConversationCursor } from "../../../../../../src/agent-conversation";

const props = withDefaults(defineProps<{
  inline?: boolean;
  bare?: boolean;
  historyEntryId?:string;
  reportRevision?: string;
  historySource?: ReportRef;
  active?: boolean;
  paneId: string;
  agentId: string;
  /** 見出しに出す名前（親の pane の呼び名）。 */
  parentName: string;
  /** 種類と説明（見出し）。 */
  title: string;
}>(), { active: true });
const emit = defineEmits<{ close: [] }>();

const native = inject(NativeCompositionKey, null);
const reader = native && props.reportRevision && (!props.historyEntryId || props.historySource) ? new NativeChildTranscript(native,props.paneId,props.agentId,props.reportRevision,props.historyEntryId && props.historySource ? {entryId:props.historyEntryId,source:props.historySource} : undefined) : null;

const POLL_MS = 1500;
/** 窓に溜める件数の上限（古いものから捨てる）。 */
const KEEP_MAX = 800;
const W = 440;
const H = 380;

interface Row {
  n: number;
  e: SubagentTranscriptEntry;
}
const rows = ref<Row[]>([]);
let seq = 0;
let cursor: ConversationCursor | null = null;
const omittedBefore = ref(false);
/** 1 行が長すぎて、一部を省いた（一度でもあれば出す）。 */
const clipped = ref(false);
const running = ref(true);
const observedState=ref<AgentSubagentTranscriptResult["state"]>();
const taskState=computed(()=>observedState.value==="unknown"?"状態不明":observedState.value==="idle"?"待機中":observedState.value==="working"?"実行中":running.value?"実行中":"終了");
type Status = "loading" | "ok" | "pending" | "unreadable" | "gone" | "error";
const status = ref<Status>("loading");
const reason = ref("");

const scroller = ref<HTMLElement | null>(null);
const root = ref<HTMLElement | null>(null);

function apply(r: ChildPage): void {
  const el=scroller.value, atBottom=!el || el.scrollTop+el.clientHeight>=el.scrollHeight-24;
  if(r.reset){rows.value=[];omittedBefore.value=false;clipped.value=false;}
  omittedBefore.value ||= r.omitted_before; clipped.value ||= r.clipped || r.entries.some(e=>e.truncated);
  running.value=r.running; observedState.value=r.state; cursor=r.cursor;
  if(r.status==='ok') {
    status.value='ok';
    const mapped: SubagentTranscriptEntry[]=r.entries.map(e=> e.kind==='tool' ? {kind:'tool',name:e.name ?? '',text:e.text,truncated:e.truncated,...(e.at?{at:e.at}:{})} : e.kind==='result' ? {kind:'result',text:e.text,truncated:e.truncated,...(e.error===null?{}:{error:e.error}),...(e.at?{at:e.at}:{})} : {kind:e.kind,text:e.text,truncated:e.truncated,...(e.at?{at:e.at}:{})});
    const next=[...rows.value,...mapped.map(e=>({n:seq++,e}))]; if(next.length>KEEP_MAX){next.splice(0,next.length-KEEP_MAX);omittedBefore.value=true;} rows.value=next;
  } else {status.value=r.status; reason.value=r.reason ?? '記録を読めません';}
  if(atBottom)void nextTick(()=>{if(scroller.value)scroller.value.scrollTop=scroller.value.scrollHeight;});
}

let inflight = false;
let stopped = false;
const visible = () => props.active !== false && document.visibilityState !== 'hidden';
async function poll(): Promise<void> {
  if (inflight || stopped || !reader || !visible()) return;
  inflight=true;
  try { const page=await reader.read(cursor); if(!stopped && visible() && reader.current())apply(page); }
  catch { if(!stopped){ status.value='error'; if(!reader.current()){rows.value=[];status.value='gone';stopped=true;stop();} } }
  finally { inflight=false; }
}

const removeReportListener = native?.onReportedSessionChanged(pane => {
  if (pane === props.paneId && reader && !reader.current()) { rows.value=[]; status.value='gone'; stopped=true; stop(); reader.close(); }
});
let timer: ReturnType<typeof setInterval> | undefined;
function stop(): void {
  if (timer !== undefined) clearInterval(timer);
  timer = undefined;
}

// --- 位置（窓を、親の箱の右上に置く。見出しをつかんで動かす。大きさは縁の CSS の resize）----------------------------------------
/** 最初の上の位置（右上の「キー一覧」の表示と重ならないよう、少し下げる）。 */
const TOP = 56;
const pos = ref({ x: 16, y: TOP });
let drag: { px: number; py: number; x: number; y: number } | null = null;
function boxOfParent(): { w: number; h: number } {
  const p = root.value?.parentElement;
  return { w: p?.clientWidth ?? 0, h: p?.clientHeight ?? 0 };
}
function clampPos(x: number, y: number): { x: number; y: number } {
  const b = boxOfParent();
  const w = root.value?.offsetWidth ?? W;
  const h = root.value?.offsetHeight ?? H;
  return {
    x: Math.max(0, Math.min(x, Math.max(0, b.w - w))),
    y: Math.max(0, Math.min(y, Math.max(0, b.h - h))),
  };
}
function onGripDown(ev: PointerEvent): void {
  if (props.inline || ev.button !== 0) return;
  drag = { px: ev.clientX, py: ev.clientY, x: pos.value.x, y: pos.value.y };
  (ev.currentTarget as HTMLElement).setPointerCapture?.(ev.pointerId);
}
function onGripMove(ev: PointerEvent): void {
  if (!drag) return;
  pos.value = clampPos(drag.x + ev.clientX - drag.px, drag.y + ev.clientY - drag.py);
}
function onGripUp(): void {
  drag = null;
}
function onKeydown(ev: KeyboardEvent): void {
  if (ev.isComposing) return;
  if (ev.key === "Escape") {
    ev.preventDefault();
    ev.stopPropagation();
    emit("close");
    return;
  }
  // 窓の中のキー（スクロール・折りたたみの開閉）を、グラフ画面（ズーム・ノードの操作）へ渡さない。Tab は窓の外へ出られるよう、止めない。
  if (ev.key !== "Tab") ev.stopPropagation();
}

onMounted(() => {
  const b = boxOfParent();
  if (!props.inline && b.w > 0) pos.value = clampPos(b.w - W - 16, TOP);
  if(reader) void reader.open().then(ok=>{if(ok&&!stopped)void poll();else if(!stopped)status.value='gone';}).catch(()=>{if(!stopped)status.value='error';});
  else status.value='unreadable';
  timer = setInterval(() => void poll(), POLL_MS);
  void nextTick(() => root.value?.focus({ preventScroll: true }));
});
onBeforeUnmount(() => {
  stopped = true;
  stop();
  reader?.close();
  removeReportListener?.();
});
watch(() => props.active, active => { if(active !== false) void poll(); });

const heading = computed(() => `${props.title || "サブエージェント"} — ${props.parentName}`);
const note = computed(() => {
  switch (status.value) {
    case "loading":
      return "読み込んでいます…";
    case "pending":
      return "記録がまだありません（始まったばかりです）";
    case "unreadable":
      return reason.value;
    case "gone":
      return "このサブエージェントの記録は、もう読めません（今までの表示は残してあります）";
    case "error":
      return "記録を取れませんでした（つなぎ直すと続きます）";
    default:
      return rows.value.length === 0 ? "まだ書かれたものがありません" : "";
  }
});
const preview = (t: string): string => t.replace(/\s+/g, " ").slice(0, 80);
</script>

<template>
  <section
    ref="root"
    class="sat"
    :class="{'sat-inline': inline}"
    role="region"
    aria-label="サブエージェントの記録（読むだけ）"
    tabindex="-1"
    data-subagent-transcript
    :data-agent-id="agentId"
    :style="inline ? undefined : { left: `${pos.x}px`, top: `${pos.y}px`, width: `${W}px`, height: `${H}px` }"
    @keydown="onKeydown"
    @pointerdown.stop
    @wheel.stop
  >
    <header v-if="!bare" class="sat-head">
      <div
        class="sat-grip"
        @pointerdown="onGripDown"
        @pointermove="onGripMove"
        @pointerup="onGripUp"
        @pointercancel="onGripUp"
      >
        <span class="sat-name" :title="heading">{{ heading }}</span>
        <span class="sat-state" data-subagent-transcript-state>{{
          taskState
        }}</span>
      </div>
      <button data-assistant-feature
        type="button"
        class="sat-btn sat-close"
        :aria-label="inline ? '会話を閉じる' : '記録の窓を閉じる'"
        @click="emit('close')"
      >
        ×
      </button>
    </header>
    <div ref="scroller" class="sat-body" role="log" aria-live="off" tabindex="0" aria-label="記録">
      <p v-if="omittedBefore" class="sat-note">長いので、先頭のほうを省いています</p>
      <p v-if="clipped" class="sat-note" data-subagent-transcript-clipped>一部を省いています</p>
      <template v-for="r in rows" :key="r.n">
        <div v-if="r.e.kind === 'prompt'" class="sat-row sat-prompt" data-kind="prompt">
          <span class="sat-tag">指示</span>
          <span class="sat-text">{{ r.e.text }}</span>
        </div>
        <div v-else-if="r.e.kind === 'say'" class="sat-row sat-say" data-kind="say">
          <span class="sat-tag">発言</span>
          <span class="sat-text">{{ r.e.text }}</span>
        </div>
        <div v-else-if="r.e.kind === 'tool'" class="sat-row sat-tool" data-kind="tool">
          <span class="sat-tag">道具</span>
          <span class="sat-text"
            ><strong>{{ r.e.name }}</strong> {{ r.e.text }}</span
          >
        </div>
        <details v-else class="sat-row sat-result" data-kind="result">
          <summary>
            <span class="sat-tag">{{ r.e.error ? "結果（エラー）" : "結果" }}</span>
            <span class="sat-preview">{{ preview(r.e.text) }}</span>
          </summary>
          <pre class="sat-pre">{{ r.e.text }}{{ r.e.truncated ? "\n…（先頭だけ）" : "" }}</pre>
        </details>
      </template>
      <p v-if="note" class="sat-note" role="status" data-subagent-transcript-note>{{ note }}</p>
    </div>
    <footer v-if="!bare" class="sat-foot">この記録の窓は閲覧専用です</footer>
  </section>
</template>

<style scoped>
.sat {
  position: absolute;
  z-index: 40;
  box-sizing: border-box;
  display: flex;
  flex-direction: column;
  min-width: 280px;
  min-height: 160px;
  max-width: 100%;
  max-height: 100%;
  resize: both;
  overflow: hidden;
  background: var(--soda-bg, #1e1f29);
  color: var(--soda-fg, #f8f8f2);
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: var(--soda-shape-radius, 4px);
  box-shadow: var(--soda-shape-shadow, 0 4px 16px rgb(0 0 0 / 45%));
  font-size: 12px;
}
.sat.sat-inline {
  position: relative;
  width: 100%;
  height: 340px;
  min-width: 0;
  max-height: 50vh;
  resize: none;
  box-shadow: none;
  margin-top: 0.5em;
}
.sat-inline .sat-grip { cursor: default; }
.sat:focus {
  outline: 2px solid var(--soda-accent, #6070a1);
  outline-offset: -2px;
}
.sat-head {
  display: flex;
  align-items: center;
  gap: 6px;
  flex: none;
  min-height: 0;
  height: 24px;
  padding: 0 6px;
  border-bottom: 1px solid var(--soda-menu-border, #44475a);
  background: var(--soda-menu-bg, #282a36);
  font-size: 0.9em;
}
.sat-grip {
  display: flex;
  align-items: center;
  gap: 6px;
  flex: 1 1 auto;
  min-width: 0;
  align-self: stretch;
  cursor: move;
  touch-action: none;
  user-select: none;
}
.sat-name {
  font-weight: 600;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  min-width: 0;
}
.sat-state {
  flex: none;
  color: var(--soda-state-idle, #8a9ad0);
}
.sat-btn {
  flex: none;
  min-height: 0;
  height: 20px;
  padding: 0 6px;
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: var(--soda-shape-radius-s, 3px);
  background: transparent;
  color: inherit;
  font: inherit;
  cursor: pointer;
}
.sat-btn:hover {
  background: var(--soda-menu-hover-bg, #343746);
}
.sat-body {
  flex: 1 1 auto;
  min-height: 0;
  overflow: auto;
  overscroll-behavior: contain;
  padding: 6px 8px;
  user-select: text;
}
.sat-row {
  display: flex;
  gap: 8px;
  margin: 0 0 6px;
  line-height: 1.45;
}
.sat-tag {
  flex: none;
  min-width: 3.2em;
  color: var(--soda-state-idle, #8a9ad0);
  font-size: 0.9em;
}
.sat-text {
  min-width: 0;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
.sat-prompt .sat-text {
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 85%, transparent);
}
.sat-tool .sat-text {
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 78%, transparent);
}
.sat-result {
  display: block;
}
.sat-result summary {
  display: flex;
  gap: 8px;
  cursor: pointer;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 70%, transparent);
}
.sat-preview {
  min-width: 0;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.sat-pre {
  margin: 4px 0 0 0;
  padding: 4px 6px;
  max-height: 14em;
  overflow: auto;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  background: var(--soda-subtle-bg, #343746);
  border-radius: var(--soda-shape-radius-s, 3px);
  font-family: var(--soda-mono, monospace);
  font-size: 0.95em;
}
.sat-note {
  margin: 4px 0;
  color: var(--soda-warn-fg, #ffb86c);
}
.sat-foot {
  flex: none;
  padding: 1px 6px;
  line-height: 1.25;
  border-top: 1px solid var(--soda-menu-border, #44475a);
  background: var(--soda-menu-bg, #282a36);
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 70%, transparent);
  font-size: 0.9em;
}
</style>
