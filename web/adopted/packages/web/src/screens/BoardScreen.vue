<script setup lang="ts">
import { computed, inject, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { ConnectionKey } from "../injection.js";
import { useNormalSessionStore } from "../store/normalSession.js";
import { useViewStore } from "../store/view.js";
import { openRightPanel, setPjViewMode } from "../store/pjPanel.js";

const props = withDefaults(defineProps<{ drawer?: boolean }>(), { drawer: false });

interface ChannelInfo {
  id: string;
  slug: string;
  name: string;
  workspaceId: string | null;
  description: string;
  createdAtMs: number;
  messageCount: number;
  pinnedCount: number;
  lastMessageAtMs: number | null;
}

interface BoardMessage {
  id: string;
  channelId: string;
  authorType: "human" | "agent" | "captain" | string;
  authorName: string;
  paneId: string | null;
  body: string;
  pinned: boolean;
  createdAtMs: number;
}

const view = useViewStore();
const session = useNormalSessionStore();
const conn = inject(ConnectionKey, null);

const channels = ref<ChannelInfo[]>([]);
const activeChannelId = ref<string>("general");
const messages = ref<BoardMessage[]>([]);
const loading = ref(false);
const posting = ref(false);
const error = ref("");
const onlyPinned = ref(false);

const creatingChannel = ref(false);
const newChannelName = ref("");
const newChannelDesc = ref("");
const draftBody = ref("");
const streamEl = ref<HTMLElement | null>(null);

let pollTimer: ReturnType<typeof setInterval> | undefined;

const activeChannel = computed(
  () => channels.value.find((c) => c.id === activeChannelId.value) ?? channels.value[0] ?? null,
);
const displayedMessages = computed(() =>
  onlyPinned.value ? messages.value.filter((m) => m.pinned) : messages.value,
);
const pinnedMessages = computed(() => messages.value.filter((m) => m.pinned));

async function fetchChannels(): Promise<void> {
  try {
    const resp = await fetch("/api/v1/board/channels", { credentials: "same-origin" });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    const data = (await resp.json()) as { channels: ChannelInfo[] };
    channels.value = data.channels ?? [];
    if (!channels.value.some((c) => c.id === activeChannelId.value) && channels.value[0]) {
      activeChannelId.value = channels.value[0].id;
    }
  } catch (e) {
    error.value = e instanceof Error ? e.message : "チャンネル一覧を取得できませんでした";
  }
}

async function fetchMessages(scrollToBottom = false): Promise<void> {
  const id = activeChannelId.value;
  if (!id) return;
  try {
    const resp = await fetch(`/api/v1/board/channels/${encodeURIComponent(id)}/messages`, {
      credentials: "same-origin",
    });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    const data = (await resp.json()) as { messages: BoardMessage[] };
    const prevLen = messages.value.length;
    messages.value = data.messages ?? [];
    error.value = "";
    if (scrollToBottom || messages.value.length > prevLen) {
      await nextTick();
      if (streamEl.value) streamEl.value.scrollTop = streamEl.value.scrollHeight;
    }
  } catch (e) {
    error.value = e instanceof Error ? e.message : "メッセージを取得できませんでした";
  }
}

async function refreshAll(scroll = false): Promise<void> {
  loading.value = true;
  try {
    await fetchChannels();
    await fetchMessages(scroll);
  } finally {
    loading.value = false;
  }
}

async function createChannel(): Promise<void> {
  const name = newChannelName.value.trim();
  if (!name) return;
  try {
    const resp = await fetch("/api/v1/board/channels", {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ name, description: newChannelDesc.value.trim() }),
    });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    const data = (await resp.json()) as { channel: ChannelInfo };
    newChannelName.value = "";
    newChannelDesc.value = "";
    creatingChannel.value = false;
    await fetchChannels();
    activeChannelId.value = data.channel.id;
    await fetchMessages(true);
  } catch (e) {
    error.value = e instanceof Error ? e.message : "チャンネルを作成できませんでした";
  }
}

async function deleteChannel(id: string): Promise<void> {
  if (id === "general") return;
  if (!window.confirm("このチャンネルとメッセージをすべて削除しますか？")) return;
  try {
    const resp = await fetch(`/api/v1/board/channels/${encodeURIComponent(id)}`, {
      method: "DELETE",
      credentials: "same-origin",
    });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    if (activeChannelId.value === id) activeChannelId.value = "general";
    await refreshAll(true);
  } catch (e) {
    error.value = e instanceof Error ? e.message : "チャンネルを削除できませんでした";
  }
}

async function sendMessage(): Promise<void> {
  const body = draftBody.value.trim();
  if (!body || posting.value || !activeChannelId.value) return;
  posting.value = true;
  error.value = "";
  try {
    const resp = await fetch(
      `/api/v1/board/channels/${encodeURIComponent(activeChannelId.value)}/messages`,
      {
        method: "POST",
        credentials: "same-origin",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ authorType: "human", authorName: "あなた", body }),
      },
    );
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    draftBody.value = "";
    await fetchChannels();
    await fetchMessages(true);
  } catch (e) {
    error.value = e instanceof Error ? e.message : "投稿できませんでした";
  } finally {
    posting.value = false;
  }
}

async function togglePin(msg: BoardMessage): Promise<void> {
  try {
    const resp = await fetch(`/api/v1/board/messages/${encodeURIComponent(msg.id)}/pin`, {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ pinned: !msg.pinned }),
    });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    await fetchChannels();
    await fetchMessages(false);
  } catch (e) {
    error.value = e instanceof Error ? e.message : "ピン留めを変更できませんでした";
  }
}

function jumpToPane(paneId: string): void {
  const pane = session.panes.get(paneId);
  const tab = pane ? session.tabs.get(pane.tabId) : undefined;
  setPjViewMode("terminal");
  view.setScreen("base");
  if (tab) view.selectWorkspace(tab.workspaceId);
  if (pane) view.tabId = pane.tabId;
  view.focusPane(paneId);
  void conn?.request("pane.focus", { paneId }).catch(() => undefined);
}

function onComposerKeydown(ev: KeyboardEvent): void {
  if ((ev.ctrlKey || ev.metaKey) && ev.key === "Enter") {
    ev.preventDefault();
    void sendMessage();
  }
}

function selectChannel(id: string): void {
  activeChannelId.value = id;
  onlyPinned.value = false;
  void fetchMessages(true);
}

function returnToRightPanel(): void {
  openRightPanel("board");
  view.setScreen("base");
}

watch(
  () => view.screen,
  (s) => {
    if (s === "board" || props.drawer) void refreshAll(false);
  },
);

onMounted(() => {
  void refreshAll(true);
  pollTimer = setInterval(() => {
    if ((view.screen === "board" || props.drawer) && !document.hidden) {
      void fetchChannels();
      void fetchMessages(false);
    }
  }, 3000);
});
onBeforeUnmount(() => {
  if (pollTimer) clearInterval(pollTimer);
});
</script>

<template>
  <section class="board-screen" :class="{ 'board-drawer-mode': drawer }" data-board-screen aria-label="連絡板（チャンネル）">
    <!-- Left Channel List (hidden in compact right-drawer mode) -->
    <aside v-if="!drawer" class="board-channels">
      <header class="ch-head">
        <h2>連絡板</h2>
        <button type="button" class="ch-add-btn" @click="creatingChannel = !creatingChannel">
          {{ creatingChannel ? "閉じる" : "+ 作成" }}
        </button>
      </header>

      <form v-if="creatingChannel" class="ch-create-form" @submit.prevent="createChannel">
        <input v-model="newChannelName" type="text" placeholder="チャンネル名（例: 操舵室開発）" required />
        <input v-model="newChannelDesc" type="text" placeholder="用途メモ（任意）" />
        <button type="submit" class="board-btn primary">作成する</button>
      </form>

      <div class="ch-list" role="list">
        <div
          v-for="ch in channels"
          :key="ch.id"
          class="ch-item"
          :class="{ active: ch.id === activeChannelId }"
          role="listitem"
        >
          <button type="button" class="ch-select" @click="selectChannel(ch.id)">
            <span class="ch-name"># {{ ch.name }}</span>
            <span v-if="ch.messageCount > 0" class="ch-count">{{ ch.messageCount }}</span>
          </button>
          <button
            v-if="ch.id !== 'general'"
            type="button"
            class="ch-del"
            title="チャンネルを削除"
            aria-label="チャンネルを削除"
            @click.stop="deleteChannel(ch.id)"
          >
            ×
          </button>
        </div>
      </div>

      <footer class="ch-cli-hint">
        <small>AI からの投稿:</small>
        <code>sodactl board post {{ activeChannel?.slug ?? "general" }} "内容"</code>
      </footer>
    </aside>

    <!-- Right Channel Stream -->
    <main class="board-main">
      <header class="board-head">
        <div class="board-title-wrap">
          <select
            v-if="drawer"
            :value="activeChannelId"
            class="drawer-ch-select"
            aria-label="チャンネルを選択"
            @change="selectChannel(($event.target as HTMLSelectElement).value)"
          >
            <option v-for="ch in channels" :key="ch.id" :value="ch.id"># {{ ch.name }}</option>
          </select>
          <template v-else>
            <h1># {{ activeChannel?.name ?? "全体連絡" }}</h1>
            <small v-if="activeChannel?.description">{{ activeChannel.description }}</small>
          </template>
        </div>
        <div class="board-head-actions">
          <button
            v-if="!drawer"
            type="button"
            class="board-btn"
            data-return-right-panel
            title="端末画面へ戻り右サイドバーに表示"
            @click="returnToRightPanel"
          >
            右パネルに戻す
          </button>
          <button
            type="button"
            class="board-btn"
            :aria-pressed="onlyPinned"
            @click="onlyPinned = !onlyPinned"
          >
            ピン留め ({{ pinnedMessages.length }})
          </button>
          <button type="button" class="board-btn" :disabled="loading" @click="refreshAll(false)">
            更新
          </button>
        </div>
      </header>

      <p v-if="error" class="board-err" role="alert">{{ error }}</p>

      <div ref="streamEl" class="board-stream" data-board-stream>
        <div v-if="!displayedMessages.length" class="board-empty">
          <p v-if="onlyPinned">ピン留めされたメッセージはありません。</p>
          <p v-else>まだ投稿がありません。人間からの指示や、<code>sodactl board post</code> からの AI 報告がここに並びます。</p>
        </div>

        <article
          v-for="msg in displayedMessages"
          :key="msg.id"
          class="msg-card"
          :class="{
            'msg-human': msg.authorType === 'human',
            'msg-captain': msg.authorType === 'captain',
            'msg-pinned': msg.pinned,
          }"
        >
          <div class="msg-head">
            <div class="msg-author">
              <strong>{{ msg.authorName }}</strong>
              <span class="role-badge" :class="'role-' + msg.authorType">
                {{ msg.authorType === "human" ? "人間" : msg.authorType === "captain" ? "船長" : "AI" }}
              </span>
              <span v-if="msg.pinned" class="pin-badge">ピン留め</span>
            </div>
            <div class="msg-meta">
              <button
                v-if="msg.paneId && session.panes.has(msg.paneId)"
                type="button"
                class="meta-btn"
                @click="jumpToPane(msg.paneId)"
              >
                ペインへ移動
              </button>
              <button type="button" class="meta-btn" @click="togglePin(msg)">
                {{ msg.pinned ? "ピン解除" : "ピン留め" }}
              </button>
              <time>{{ new Date(msg.createdAtMs).toLocaleTimeString() }}</time>
            </div>
          </div>
          <div class="msg-body">{{ msg.body }}</div>
        </article>
      </div>

      <form class="board-composer" @submit.prevent="sendMessage">
        <textarea
          v-model="draftBody"
          rows="2"
          :placeholder="`# ${activeChannel?.name ?? '全体連絡'} に投稿（Ctrl+Enter で送信）…`"
          @keydown="onComposerKeydown"
        />
        <button type="submit" class="board-btn primary send-btn" :disabled="posting || !draftBody.trim()">
          {{ posting ? "送信中…" : "投稿" }}
        </button>
      </form>
    </main>
  </section>
</template>

<style scoped>
.board-screen {
  height: 100%;
  display: flex;
  min-width: 0;
  min-height: 0;
  background: var(--soda-bg, #1e1f29);
  color: var(--soda-fg, #f8f8f2);
}
.board-channels {
  width: 245px;
  flex: none;
  display: flex;
  flex-direction: column;
  border-right: 1px solid var(--soda-menu-border, #44475a);
  background: color-mix(in srgb, var(--soda-menu-bg, #282a36) 72%, var(--soda-bg, #1e1f29));
  min-height: 0;
}
.ch-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 13px 14px;
  border-bottom: 1px solid var(--soda-menu-border);
}
.ch-head h2 {
  margin: 0;
  font-size: 15px;
}
.ch-add-btn,
.board-btn {
  font: inherit;
  font-size: 12px;
  color: inherit;
  background: var(--soda-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 7px;
  padding: 4px 10px;
  cursor: pointer;
}
.board-btn.primary {
  border-color: var(--soda-accent);
  background: color-mix(in srgb, var(--soda-accent) 20%, var(--soda-bg));
  font-weight: 600;
}
.board-btn[aria-pressed="true"] {
  border-color: var(--soda-accent);
  background: color-mix(in srgb, var(--soda-accent) 22%, var(--soda-menu-bg));
}
.ch-create-form {
  display: grid;
  gap: 6px;
  padding: 10px 12px;
  border-bottom: 1px solid var(--soda-menu-border);
}
.ch-create-form input {
  font: inherit;
  font-size: 12px;
  color: inherit;
  background: var(--soda-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 6px;
  padding: 5px 8px;
}
.ch-list {
  flex: 1;
  overflow-y: auto;
  padding: 8px 6px;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.ch-item {
  display: flex;
  align-items: center;
  border-radius: 7px;
  border: 1px solid transparent;
}
.ch-item:hover {
  background: var(--soda-menu-hover-bg, #343746);
}
.ch-item.active {
  background: color-mix(in srgb, var(--soda-accent) 20%, var(--soda-menu-bg));
  border-color: color-mix(in srgb, var(--soda-accent) 45%, transparent);
}
.ch-select {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  min-width: 0;
  text-align: left;
  font: inherit;
  font-size: 12.5px;
  color: inherit;
  background: transparent;
  border: 0;
  padding: 7px 10px;
  cursor: pointer;
}
.ch-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ch-count {
  font-size: 10.5px;
  padding: 1px 6px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--soda-fg) 12%, transparent);
}
.ch-del {
  flex: none;
  border: 0;
  background: transparent;
  color: color-mix(in srgb, var(--soda-fg) 55%, transparent);
  padding: 4px 8px;
  cursor: pointer;
}
.ch-del:hover {
  color: var(--soda-warn-fg, #e3b85f);
}
.ch-cli-hint {
  padding: 10px 12px;
  border-top: 1px solid var(--soda-menu-border);
  display: grid;
  gap: 4px;
  font-size: 11px;
  color: color-mix(in srgb, var(--soda-fg) 68%, transparent);
}
.ch-cli-hint code {
  font-size: 10.5px;
  background: var(--soda-bg);
  padding: 4px 6px;
  border-radius: 5px;
  overflow-wrap: anywhere;
}
.board-main {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
}
.board-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 12px 20px;
  border-bottom: 1px solid var(--soda-menu-border);
  flex: none;
}
.board-title-wrap h1 {
  margin: 0;
  font-size: 16px;
}
.board-title-wrap small {
  font-size: 11.5px;
  color: color-mix(in srgb, var(--soda-fg) 68%, transparent);
}
.board-head-actions {
  display: flex;
  gap: 8px;
}
.board-err {
  margin: 8px 20px 0;
  font-size: 12px;
  color: var(--soda-warn-fg, #e3b85f);
}
.board-stream {
  flex: 1;
  overflow-y: auto;
  padding: 16px 22px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.board-empty {
  padding: 36px 16px;
  text-align: center;
  font-size: 13px;
  color: color-mix(in srgb, var(--soda-fg) 68%, transparent);
}
.msg-card {
  max-width: 920px;
  background: var(--soda-menu-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 11px;
  padding: 11px 14px;
  display: grid;
  gap: 6px;
}
.msg-human {
  border-left: 3px solid var(--soda-accent, #62d8bd);
  background: color-mix(in srgb, var(--soda-accent, #62d8bd) 8%, var(--soda-menu-bg));
}
.msg-captain {
  border-left: 3px solid var(--soda-warn-fg, #e3b85f);
}
.msg-pinned {
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--soda-accent) 40%, transparent);
}
.msg-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
}
.msg-author {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 13px;
}
.role-badge,
.pin-badge {
  font-size: 10px;
  padding: 1px 6px;
  border-radius: 999px;
}
.role-human {
  background: color-mix(in srgb, var(--soda-accent) 20%, transparent);
  color: var(--soda-accent, #62d8bd);
}
.role-agent {
  background: rgba(153, 146, 255, 0.2);
  color: #b4afff;
}
.role-captain {
  background: rgba(232, 184, 92, 0.2);
  color: #e8b85c;
}
.pin-badge {
  background: color-mix(in srgb, var(--soda-fg) 12%, transparent);
}
.msg-meta {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-size: 11px;
  color: color-mix(in srgb, var(--soda-fg) 65%, transparent);
}
.meta-btn {
  font: inherit;
  font-size: 11px;
  color: inherit;
  background: transparent;
  border: 1px solid color-mix(in srgb, var(--soda-menu-border) 80%, transparent);
  border-radius: 5px;
  padding: 1px 6px;
  cursor: pointer;
}
.meta-btn:hover {
  color: var(--soda-fg);
  border-color: var(--soda-accent);
}
.msg-body {
  font-size: 13px;
  line-height: 1.6;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
.board-composer {
  display: flex;
  gap: 10px;
  align-items: flex-end;
  padding: 12px 20px;
  border-top: 1px solid var(--soda-menu-border);
  background: color-mix(in srgb, var(--soda-menu-bg) 60%, var(--soda-bg));
  flex: none;
}
.board-composer textarea {
  flex: 1;
  font: inherit;
  font-size: 13px;
  color: inherit;
  background: var(--soda-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 9px;
  padding: 8px 12px;
  resize: vertical;
  min-height: 44px;
}
.board-composer textarea:focus {
  outline: none;
  border-color: var(--soda-accent);
}
.send-btn {
  padding: 9px 18px;
  font-size: 13px;
}
.drawer-ch-select {
  font: inherit;
  font-size: 12.5px;
  font-weight: 600;
  color: inherit;
  background: var(--soda-bg, #1e1f29);
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 7px;
  padding: 4px 8px;
  max-width: 170px;
}
.board-drawer-mode .board-head {
  padding: 8px 12px;
}
.board-drawer-mode .board-stream {
  padding: 10px 12px;
}
.board-drawer-mode .board-composer {
  padding: 8px 12px;
}
</style>
