<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from "vue";
import { useNormalSessionStore } from "../store/normalSession.js";
import { useSeenStore, displayStateFor } from "../store/seen.js";
import { useViewStore } from "../store/view.js";
import { closeCaptainDrawer, openRightPanel, toggleInboxDrawer } from "../store/pjPanel.js";

const props = withDefaults(defineProps<{ drawer?: boolean }>(), { drawer: false });

interface ChatMessage {
  role: string;
  text: string;
  timestamp?: number;
}

const session = useNormalSessionStore();
const seen = useSeenStore();
const view = useViewStore();

const messages = ref<ChatMessage[]>([]);
const openTaskCount = ref(0);
const draft = ref("");
const sending = ref(false);
const error = ref("");
const feedback = ref("");
const streamEl = ref<HTMLElement | null>(null);
let pollTimer: ReturnType<typeof setInterval> | undefined;

const briefing = computed(() => {
  let working = 0, blocked = 0, done = 0;
  for (const pane of session.panes.values()) {
    if (!pane.agent) continue;
    const st = displayStateFor(pane.agent, seen.getSeenSeq(pane.agent.instanceId, pane.agent.serverSeenSeq));
    if (st === "working") working++;
    else if (st === "blocked") blocked++;
    else if (st === "done") done++;
  }
  return { working, blocked, done, workspaces: session.workspaces.size };
});

async function pollChat(scroll = false): Promise<void> {
  try {
    const [chatRes, taskRes] = await Promise.all([
      fetch("/api/v1/assistant/chat", { credentials: "same-origin" }),
      fetch("/api/v1/work-items", { credentials: "same-origin" }),
    ]);
    if (chatRes.ok) {
      const data = (await chatRes.json()) as { messages?: ChatMessage[] };
      const prevLen = messages.value.length;
      messages.value = data.messages ?? [];
      if (scroll || messages.value.length > prevLen) {
        await nextTick();
        if (streamEl.value) streamEl.value.scrollTop = streamEl.value.scrollHeight;
      }
    }
    if (taskRes.ok) {
      const tdata = (await taskRes.json()) as { items?: { status: string }[] };
      openTaskCount.value = (tdata.items ?? []).filter((i) => i.status !== "done").length;
    }
  } catch {
    // quiet background poll
  }
}

async function send(): Promise<void> {
  const text = draft.value.trim();
  if (!text || sending.value) return;
  sending.value = true;
  error.value = "";
  feedback.value = "";
  try {
    const resp = await fetch("/api/v1/assistant/chat", {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ text }),
    });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    draft.value = "";
    await pollChat(true);
  } catch (e) {
    error.value = e instanceof Error ? e.message : "船長へ送信できませんでした";
  } finally {
    sending.value = false;
  }
}

async function createTaskFromMessage(msg: ChatMessage): Promise<void> {
  const firstLine = msg.text.split("\n")[0]?.trim().slice(0, 120) || "船長からのタスク";
  try {
    const resp = await fetch("/api/v1/work-items", {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        title: firstLine,
        description: msg.text,
        priority: "medium",
        assignee: "船長",
        source: "captain",
      }),
    });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    feedback.value = "タスクボードへ登録しました";
    await pollChat(false);
  } catch {
    error.value = "タスク登録に失敗しました";
  }
}

async function shareToGeneralBoard(msg: ChatMessage): Promise<void> {
  try {
    const resp = await fetch("/api/v1/board/channels/general/messages", {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        authorType: "captain",
        authorName: "船長",
        body: msg.text,
      }),
    });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    feedback.value = "#全体連絡 へ共有しました";
  } catch {
    error.value = "連絡板への共有に失敗しました";
  }
}

function expandToFull(): void {
  closeCaptainDrawer();
  view.setScreen("captain");
}

function openInbox(): void {
  if (props.drawer) toggleInboxDrawer();
  else view.setScreen("inbox");
}

function openTasks(): void {
  closeCaptainDrawer();
  view.setScreen("schedule");
}

function openBoard(): void {
  closeCaptainDrawer();
  view.setScreen("board");
}

function returnToRightPanel(): void {
  openRightPanel("captain");
  view.setScreen("base");
}

function onKeydown(ev: KeyboardEvent): void {
  if ((ev.ctrlKey || ev.metaKey) && ev.key === "Enter") {
    ev.preventDefault();
    void send();
  }
}

onMounted(() => {
  void pollChat(true);
  pollTimer = setInterval(() => {
    if (!document.hidden) void pollChat(false);
  }, 4000);
});
onBeforeUnmount(() => {
  if (pollTimer) clearInterval(pollTimer);
});
</script>

<template>
  <section class="captain-panel" :class="{ 'captain-drawer': drawer }" data-captain-panel aria-label="船長（総監督司令室）">
    <header v-if="!drawer" class="cap-head">
      <div>
        <h2>船長（総監督）</h2>
        <small>デスクトップアシスタントと同一セッション同期</small>
      </div>
      <div class="cap-actions">
        <button type="button" class="cap-btn" data-return-right-panel title="端末画面へ戻り右サイドバーに表示" @click="returnToRightPanel">右パネルに戻す</button>
      </div>
    </header>

    <!-- Live Cross-PJ Briefing -->
    <div class="briefing-bar">
      <div class="brief-stats">
        <span>PJ <b>{{ briefing.workspaces }}</b></span>
        <span>稼働 <b>{{ briefing.working }}</b></span>
        <span :class="{ warn: briefing.blocked > 0 }">要対応 <b>{{ briefing.blocked }}</b></span>
        <span>未完了タスク <b>{{ openTaskCount }}</b></span>
      </div>
      <div class="brief-links">
        <button type="button" class="mini-link" @click="openInbox">要対応</button>
        <button type="button" class="mini-link" @click="openTasks">タスク</button>
        <button type="button" class="mini-link" @click="openBoard">連絡板</button>
      </div>
    </div>

    <p v-if="error" class="cap-err" role="alert">{{ error }}</p>
    <p v-if="feedback" class="cap-ok" role="status">{{ feedback }}</p>

    <div ref="streamEl" class="cap-stream">
      <div v-if="!messages.length" class="cap-empty">
        <p>船長への指示・状況確認をここに送れます。</p>
        <p class="sub">デスクトップ常駐アシスタントでの会話もそのまま同期されます。</p>
      </div>
      <article
        v-for="(m, idx) in messages"
        :key="idx"
        class="cap-msg"
        :class="m.role === 'user' ? 'msg-user' : 'msg-captain'"
      >
        <div class="msg-top">
          <strong>{{ m.role === "user" ? "あなた" : "船長" }}</strong>
          <div class="msg-tools">
            <button type="button" class="mini-link" @click="createTaskFromMessage(m)">タスク化</button>
            <button type="button" class="mini-link" @click="shareToGeneralBoard(m)">連絡板へ</button>
          </div>
        </div>
        <div class="msg-text">{{ m.text }}</div>
      </article>
    </div>

    <form class="cap-composer" @submit.prevent="send">
      <textarea
        v-model="draft"
        rows="2"
        placeholder="船長に指示・相談する（Ctrl+Enter で送信）…"
        @keydown="onKeydown"
      />
      <button type="submit" class="cap-btn primary" :disabled="sending || !draft.trim()">
        {{ sending ? "送信中…" : "送信" }}
      </button>
    </form>
  </section>
</template>

<style scoped>
.captain-panel {
  height: 100%;
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  background: var(--soda-bg, #1e1f29);
  color: var(--soda-fg, #f8f8f2);
}
.cap-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 13px 18px;
  border-bottom: 1px solid var(--soda-menu-border);
  flex: none;
}
.cap-head h2 {
  margin: 0;
  font-size: 16px;
}
.cap-head small {
  font-size: 11px;
  color: color-mix(in srgb, var(--soda-fg) 68%, transparent);
}
.cap-actions {
  display: flex;
  gap: 6px;
  flex-shrink: 0;
}
.briefing-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
  padding: 9px 18px;
  background: color-mix(in srgb, var(--soda-accent, #62d8bd) 10%, var(--soda-menu-bg));
  border-bottom: 1px solid var(--soda-menu-border);
  font-size: 12px;
  flex: none;
}
.brief-stats {
  display: flex;
  gap: 12px;
  flex-wrap: wrap;
}
.brief-stats .warn {
  color: var(--soda-warn-fg, #e3b85f);
}
.brief-links {
  display: flex;
  gap: 6px;
}
.mini-link {
  font: inherit;
  font-size: 11px;
  color: inherit;
  background: var(--soda-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 6px;
  padding: 2px 8px;
  cursor: pointer;
}
.cap-err {
  margin: 8px 18px 0;
  font-size: 12px;
  color: var(--soda-warn-fg, #e3b85f);
}
.cap-ok {
  margin: 8px 18px 0;
  font-size: 12px;
  color: var(--soda-accent, #62d8bd);
}
.cap-stream {
  flex: 1;
  overflow-y: auto;
  padding: 14px 18px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.cap-empty {
  padding: 32px 12px;
  text-align: center;
  font-size: 13px;
  color: color-mix(in srgb, var(--soda-fg) 70%, transparent);
}
.cap-empty .sub {
  font-size: 11.5px;
}
.cap-msg {
  max-width: 860px;
  background: var(--soda-menu-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 10px;
  padding: 10px 13px;
  display: grid;
  gap: 6px;
}
.msg-captain {
  border-left: 3px solid var(--soda-accent, #62d8bd);
}
.msg-user {
  border-left: 3px solid #9992ff;
  background: color-mix(in srgb, #9992ff 10%, var(--soda-menu-bg));
}
.msg-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  font-size: 12px;
}
.msg-tools {
  display: flex;
  gap: 5px;
}
.msg-text {
  font-size: 13px;
  line-height: 1.6;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
.cap-composer {
  display: flex;
  gap: 8px;
  align-items: flex-end;
  padding: 12px 16px;
  border-top: 1px solid var(--soda-menu-border);
  background: color-mix(in srgb, var(--soda-menu-bg) 60%, var(--soda-bg));
  flex: none;
}
.cap-composer textarea {
  flex: 1;
  font: inherit;
  font-size: 13px;
  color: inherit;
  background: var(--soda-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 8px;
  padding: 8px 10px;
  resize: vertical;
  min-height: 42px;
}
.cap-btn {
  font: inherit;
  font-size: 12px;
  color: inherit;
  background: var(--soda-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 7px;
  padding: 6px 12px;
  cursor: pointer;
  white-space: nowrap;
  flex-shrink: 0;
}
.cap-btn.primary {
  border-color: var(--soda-accent);
  background: color-mix(in srgb, var(--soda-accent) 20%, var(--soda-bg));
  font-weight: 600;
}
</style>
