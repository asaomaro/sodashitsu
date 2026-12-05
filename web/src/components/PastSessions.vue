<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref, shallowRef } from "vue";
import { OperationError, type Client } from "../client";
import type { HistorySession } from "../agent-history";

const props = defineProps<{
  client: Client;
  canResume: boolean;
  resume: (row: HistorySession, current: () => boolean) => Promise<void>;
}>();
const emit = defineEmits<{ close: [] }>();
const dialog = ref<HTMLDialogElement>(),
  heading = ref<HTMLElement>();
const query = ref(""),
  kind = ref<"" | "claude" | "codex" | "copilot">("");
const rows = shallowRef<readonly HistorySession[]>([]),
  selected = shallowRef<HistorySession | null>(null);
const partial = ref(false),
  loaded = ref(false),
  loading = ref(false),
  starting = ref(false),
  problem = ref("");
const connection = props.client.localManagementConnection();
let generation = 0,
  closed = false,
  active = false,
  requested: {
    generation: number;
    query: string;
    kind: "" | "claude" | "codex" | "copilot";
  } | null = null;
const live = () => !closed && connection();
function invalidate() {
  generation++;
  rows.value = [];
  selected.value = null;
  partial.value = false;
  loaded.value = false;
}
function search() {
  if (!live()) return;
  invalidate();
  requested = null;
  problem.value = "";
  if (query.value.length > 200) {
    problem.value = "検索語は200文字までです。";
    return;
  }
  requested = { generation, query: query.value, kind: kind.value };
  void pump();
}
async function pump() {
  if (active || starting.value || !requested || !live()) return;
  const request = requested;
  requested = null;
  active = true;
  loading.value = true;
  const current = () => live() && generation === request.generation;
  try {
    const result = await props.client.agentSessions(
      {
        query: request.query,
        limit: 100,
        ...(request.kind ? { kind: request.kind } : {}),
      },
      current,
    );
    if (current()) {
      rows.value = result.sessions;
      partial.value = result.partial;
      loaded.value = true;
    }
  } catch {
    if (current()) problem.value = "過去のセッションを取得できませんでした。";
  } finally {
    active = false;
    if (live()) {
      loading.value = !!requested;
      if (requested) void pump();
    }
  }
}
async function start(row: HistorySession) {
  if (
    !live() ||
    active ||
    starting.value ||
    selected.value !== row ||
    !rows.value.includes(row) ||
    !props.canResume
  )
    return;
  const request = generation;
  const current = () =>
    live() &&
    generation === request &&
    selected.value === row &&
    rows.value.includes(row);
  starting.value = true;
  problem.value = "";
  try {
    await props.resume(row, current);
  } catch (error) {
    if (current()) {
      const reasons: Record<string, string> = {
        outcome_unknown:
          "再開の結果を確認できませんでした。端末の構成を確認してください。",
        agent_not_found: "記録または対象の端末が見つかりません。",
        agent_changed:
          "記録または対象の端末が変わりました。確認し直してください。",
        stale_connection:
          "接続または対象が変わりました。確認し直してください。",
        capacity: "処理が混み合っています。もう一度お試しください。",
        agent_busy: "対象の端末は別の処理中です。",
        agent_start_failed: "エージェントを起動できませんでした。",
      };
      problem.value =
        error instanceof OperationError
          ? (reasons[error.code] ??
            "再開できませんでした。対象と作業場所を確認してください。")
          : "再開できませんでした。対象と作業場所を確認してください。";
    }
  } finally {
    if (live()) {
      starting.value = false;
      if (requested) void pump();
    }
  }
}
function keyboard(event: KeyboardEvent) {
  if (event.isComposing && event.key === "Escape") {
    event.preventDefault();
    return;
  }
  if (event.key !== "Tab") return;
  const stops = [
    ...(dialog.value?.querySelectorAll<HTMLElement>(
      "button:not(:disabled),input:not(:disabled),select:not(:disabled)",
    ) ?? []),
  ];
  const index = stops.indexOf(document.activeElement as HTMLElement);
  if (
    (event.shiftKey && index <= 0) ||
    (!event.shiftKey && (index < 0 || index === stops.length - 1))
  ) {
    event.preventDefault();
    (event.shiftKey ? stops.at(-1) : stops[0])?.focus();
  }
}
onMounted(async () => {
  await nextTick();
  if (closed) return;
  dialog.value?.showModal();
  heading.value?.focus();
  search();
});
onBeforeUnmount(() => {
  closed = true;
  invalidate();
  requested = null;
  dialog.value?.close();
});
</script>
<template>
  <dialog
    ref="dialog"
    class="extension-manager past-sessions"
    aria-labelledby="past-session-title"
    @cancel.prevent="emit('close')"
    @keydown="keyboard"
    @keydown.stop
    @keyup.stop
    @paste.stop
    @wheel.stop
  >
    <div class="extension-header">
      <h2 id="past-session-title" ref="heading" tabindex="-1">
        セッション履歴
      </h2>
      <button type="button" @click="emit('close')">閉じる</button>
    </div>
    <p>このPCに保存されたClaude Code・Codex・GitHub Copilot CLIの会話です。</p>
    <form @submit.prevent="search">
      <label
        >検索<input
          v-model="query"
          aria-label="過去セッションを検索"
          placeholder="見出し・フォルダ・IDで検索" /></label
      ><label
        >エージェント<select v-model="kind">
          <option value="">すべて</option>
          <option value="claude">Claude Code</option>
          <option value="codex">Codex</option>
          <option value="copilot">GitHub Copilot CLI</option>
        </select></label
      ><button type="submit">検索・更新</button>
    </form>
    <p v-if="problem" role="alert">{{ problem }}</p>
    <p v-if="loading">読み込み中…</p>
    <p v-if="partial">探索上限内のセッションを表示しています。</p>
    <p v-if="loaded && !rows.length">セッションはありません。</p>
    <p v-if="!canResume">現在の端末がないため、再開はできません。</p>
    <ul>
      <li v-for="row in rows" :key="`${row.kind}/${row.session_id}`">
        <button
          type="button"
          :aria-pressed="selected === row"
          @click="selected = row"
        >
          <strong>{{ row.title }}</strong
          ><span
            >{{ row.kind === "claude" ? "Claude Code" : row.kind === "codex" ? "Codex" : "GitHub Copilot CLI" }} ·
            {{ row.cwd ?? "フォルダ不明" }} ·
            {{ new Date(row.updated_at).toLocaleString() }} ·
            {{ row.session_id }}</span
          ></button
        ><button
          v-if="selected === row"
          type="button"
          :disabled="!canResume || loading || starting"
          @click="start(row)"
        >
          別ペインで再開
        </button>
      </li>
    </ul>
  </dialog>
</template>
<style scoped>
.past-sessions {
  width: min(60rem, calc(100vw - 2rem));
  max-height: calc(100dvh - 2rem);
  overflow: auto;
}
form {
  display: flex;
  gap: 0.5rem;
  flex-wrap: wrap;
  align-items: end;
}
label {
  display: grid;
  gap: 0.25rem;
}
ul {
  padding: 0;
  list-style: none;
}
li {
  border-top: 1px solid currentColor;
  padding: 0.5rem 0;
  display: grid;
  gap: 0.5rem;
}
li button:first-child {
  display: grid;
  text-align: left;
  gap: 0.25rem;
}
li span {
  overflow-wrap: anywhere;
}
</style>
