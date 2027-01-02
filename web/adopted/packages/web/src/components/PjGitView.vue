<script setup lang="ts">
import { computed, inject, onMounted, ref, watch } from "vue";
import { NativeCompositionKey } from "../injection.js";
import type { GitChange, GitCommit } from "../../../../../src/git.js";
import GitHistoryGraph from "./GitHistoryGraph.vue";

const props = defineProps<{ workspaceId: string; projectDir: string }>();
const native = inject(NativeCompositionKey, null);

const tab = ref<"changes" | "history">("changes");
const loading = ref(false);
const error = ref("");
const notRepo = ref(false);

const files = ref<GitChange[]>([]);
const selectedFile = ref<{ path: string; staged: boolean } | null>(null);
const commits = ref<GitCommit[]>([]);
const graphText = ref("");
const selectedCommit = ref<string>("");

const patchText = ref("");
const patchLoading = ref(false);
const patchNote = ref("");

const stagedFiles = computed(() =>
  files.value.filter((f) => f.status !== "??" && f.status[0] && f.status[0] !== " "),
);
const unstagedFiles = computed(() =>
  files.value.filter((f) => f.status === "??" || (f.status[1] && f.status[1] !== " ")),
);

interface DiffLine {
  kind: "meta" | "hunk" | "add" | "del" | "ctx";
  text: string;
}
const diffLines = computed<DiffLine[]>(() => {
  if (!patchText.value) return [];
  return patchText.value.split("\n").map((line) => {
    if (line.startsWith("diff --git") || line.startsWith("+++") || line.startsWith("---") || line.startsWith("index "))
      return { kind: "meta", text: line };
    if (line.startsWith("@@")) return { kind: "hunk", text: line };
    if (line.startsWith("+")) return { kind: "add", text: line };
    if (line.startsWith("-")) return { kind: "del", text: line };
    return { kind: "ctx", text: line };
  });
});

function statusBadge(code: string, staged: boolean): { text: string; cls: string } {
  if (code === "??") return { text: "?", cls: "st-new" };
  const ch = (staged ? code[0] : code[1]) ?? "M";
  if (ch === "A") return { text: "A", cls: "st-add" };
  if (ch === "D") return { text: "D", cls: "st-del" };
  return { text: ch.trim() || "M", cls: "st-mod" };
}

async function loadChanges(): Promise<void> {
  if (!native) return;
  loading.value = true;
  error.value = "";
  notRepo.value = false;
  try {
    const res = await native.client.gitChanges(props.workspaceId);
    if (res.status === "not_repository") {
      notRepo.value = true;
      files.value = [];
      return;
    }
    files.value = res.files;
    // Auto-select first changed file (avoids huge whole-repo 413 git_limit!)
    const firstUnstaged = unstagedFiles.value[0];
    const firstStaged = stagedFiles.value[0];
    if (firstUnstaged) await openFileDiff(firstUnstaged.path, false);
    else if (firstStaged) await openFileDiff(firstStaged.path, true);
    else {
      selectedFile.value = null;
      patchText.value = "";
    }
  } catch (e) {
    error.value = e instanceof Error ? e.message : "Git 状態を取得できませんでした";
  } finally {
    loading.value = false;
  }
}

async function openFileDiff(path: string, staged: boolean): Promise<void> {
  if (!native) return;
  selectedFile.value = { path, staged };
  patchLoading.value = true;
  patchNote.value = "";
  error.value = "";
  try {
    const res = await native.client.gitWorktreeDiff(props.workspaceId, staged ? "staged" : "unstaged", path);
    if (res.status === "untracked") {
      patchNote.value = "未追跡ファイル";
      patchText.value = res.patch;
    } else if (res.status === "diff") {
      patchText.value = res.patch;
    } else {
      patchText.value = "";
      patchNote.value = res.status;
    }
  } catch (e) {
    patchText.value = "";
    error.value = e instanceof Error ? e.message : "差分を取得できませんでした";
  } finally {
    patchLoading.value = false;
  }
}

async function loadHistory(): Promise<void> {
  if (!native) return;
  loading.value = true;
  error.value = "";
  notRepo.value = false;
  try {
    const [hist, graph] = await Promise.all([
      native.client.gitHistory(props.workspaceId),
      native.client.gitGraph(props.workspaceId),
    ]);
    if (hist.status === "not_repository") {
      notRepo.value = true;
      commits.value = [];
      graphText.value = "";
      return;
    }
    commits.value = hist.commits;
    graphText.value = graph.status === "graph" ? graph.text : "";
    if (hist.commits[0]) await openCommitDiff(hist.commits[0].id);
  } catch (e) {
    error.value = e instanceof Error ? e.message : "コミット履歴を取得できませんでした";
  } finally {
    loading.value = false;
  }
}

function onSelectGraphLine(line: string): void {
  const m = line.match(/\b([0-9a-f]{7,64})\b/i);
  if (!m) return;
  const prefix = m[1]!.toLowerCase();
  const matched = commits.value.find((c) => c.id.toLowerCase().startsWith(prefix));
  if (matched) void openCommitDiff(matched.id);
}

async function openCommitDiff(commitId: string): Promise<void> {
  if (!native) return;
  selectedCommit.value = commitId;
  patchLoading.value = true;
  patchNote.value = "";
  error.value = "";
  try {
    const res = await native.client.gitCommitDiff(props.workspaceId, commitId, null);
    patchText.value = res.patch;
  } catch (e) {
    patchText.value = "";
    error.value = e instanceof Error ? e.message : "コミット差分を取得できませんでした（差分が大きすぎる可能性があります）";
  } finally {
    patchLoading.value = false;
  }
}

function switchTab(next: "changes" | "history"): void {
  tab.value = next;
  if (next === "changes") void loadChanges();
  else void loadHistory();
}

function refresh(): void {
  if (tab.value === "changes") void loadChanges();
  else void loadHistory();
}

watch(() => [props.workspaceId, props.projectDir], () => refresh());
onMounted(() => void loadChanges());
</script>

<template>
  <div class="pj-git" data-pj-git-view>
    <div class="git-bar">
      <div class="git-tabs" role="tablist">
        <button type="button" :aria-pressed="tab === 'changes'" @click="switchTab('changes')">
          変更差分 <span class="cnt">{{ files.length }}</span>
        </button>
        <button type="button" :aria-pressed="tab === 'history'" @click="switchTab('history')">
          コミット履歴
        </button>
      </div>
      <button type="button" class="git-refresh" :disabled="loading" @click="refresh">
        {{ loading ? "読込中…" : "更新" }}
      </button>
    </div>

    <div v-if="notRepo" class="git-empty">
      <p>この PJ フォルダは Git リポジトリではありません。</p>
    </div>

    <div v-else class="git-split">
      <!-- Left list -->
      <aside class="git-list" :class="{ wide: tab === 'history' }">
        <template v-if="tab === 'changes'">
          <p v-if="!loading && files.length === 0" class="muted-msg">作業ツリーに変更はありません。</p>
          <template v-if="stagedFiles.length">
            <div class="group-head">ステージ済み ({{ stagedFiles.length }})</div>
            <button
              v-for="f in stagedFiles"
              :key="'s:' + f.path"
              type="button"
              class="file-item"
              :class="{ active: selectedFile?.path === f.path && selectedFile?.staged }"
              @click="openFileDiff(f.path, true)"
            >
              <span class="st-badge" :class="statusBadge(f.status, true).cls">{{ statusBadge(f.status, true).text }}</span>
              <span class="f-path" :title="f.path">{{ f.path }}</span>
            </button>
          </template>
          <template v-if="unstagedFiles.length">
            <div class="group-head">未ステージ / 未追跡 ({{ unstagedFiles.length }})</div>
            <button
              v-for="f in unstagedFiles"
              :key="'u:' + f.path"
              type="button"
              class="file-item"
              :class="{ active: selectedFile?.path === f.path && !selectedFile?.staged }"
              @click="openFileDiff(f.path, false)"
            >
              <span class="st-badge" :class="statusBadge(f.status, false).cls">{{ statusBadge(f.status, false).text }}</span>
              <span class="f-path" :title="f.path">{{ f.path }}</span>
            </button>
          </template>
        </template>

        <template v-else>
          <GitHistoryGraph
            v-if="graphText"
            :history="graphText"
            @select="onSelectGraphLine"
          />
          <p v-else-if="!loading" class="muted-msg">コミット履歴がありません。</p>
        </template>
      </aside>

      <!-- Right diff pane -->
      <main class="git-diff">
        <header v-if="tab === 'changes' && selectedFile" class="diff-head">
          <code>{{ selectedFile.path }}</code>
          <span class="diff-tag">{{ selectedFile.staged ? "ステージ済み" : patchNote || "未ステージ" }}</span>
        </header>
        <header v-else-if="tab === 'history' && selectedCommit" class="diff-head">
          <code>{{ selectedCommit.slice(0, 10) }}</code>
          <span>{{ commits.find((c) => c.id === selectedCommit)?.subject }}</span>
        </header>

        <p v-if="error" class="err-msg" role="alert">{{ error }}</p>
        <p v-else-if="patchLoading" class="muted-msg">差分を読み込み中…</p>
        <div v-else-if="diffLines.length" class="diff-body">
          <div v-for="(line, i) in diffLines" :key="i" class="d-line" :class="'d-' + line.kind">{{ line.text || " " }}</div>
        </div>
        <p v-else class="muted-msg">表示する差分がありません。</p>
      </main>
    </div>
  </div>
</template>

<style scoped>
.pj-git {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-width: 0;
  min-height: 0;
  background: var(--soda-bg, #1e1f29);
  color: var(--soda-fg, #f8f8f2);
}
.git-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 8px 12px;
  border-bottom: 1px solid var(--soda-menu-border);
  background: color-mix(in srgb, var(--soda-menu-bg) 50%, var(--soda-bg));
  flex: none;
}
.git-tabs {
  display: inline-flex;
  gap: 4px;
  padding: 2px;
  border-radius: 8px;
  background: var(--soda-bg);
  border: 1px solid var(--soda-menu-border);
}
.git-tabs button {
  font: inherit;
  font-size: 12px;
  color: color-mix(in srgb, var(--soda-fg) 76%, transparent);
  background: transparent;
  border: 0;
  border-radius: 6px;
  padding: 4px 10px;
  cursor: pointer;
  display: inline-flex;
  align-items: center;
  gap: 5px;
}
.git-tabs button[aria-pressed="true"] {
  background: color-mix(in srgb, var(--soda-accent) 22%, var(--soda-menu-bg));
  color: var(--soda-fg);
  font-weight: 600;
}
.cnt {
  font-size: 10.5px;
  padding: 0 5px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--soda-fg) 12%, transparent);
}
.git-refresh {
  font: inherit;
  font-size: 11.5px;
  color: inherit;
  background: var(--soda-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 6px;
  padding: 4px 10px;
  cursor: pointer;
}
.git-empty {
  flex: 1;
  display: grid;
  place-items: center;
  color: color-mix(in srgb, var(--soda-fg) 70%, transparent);
}
.git-split {
  flex: 1;
  display: flex;
  min-width: 0;
  min-height: 0;
}
.git-list {
  width: 270px;
  flex: none;
  overflow-y: auto;
  border-right: 1px solid var(--soda-menu-border);
  padding: 8px 6px;
  display: flex;
  flex-direction: column;
  gap: 2px;
  background: color-mix(in srgb, var(--soda-menu-bg) 45%, var(--soda-bg));
}
.git-list.wide {
  width: 340px;
}
.group-head {
  font-size: 11px;
  font-weight: 600;
  color: color-mix(in srgb, var(--soda-fg) 68%, transparent);
  padding: 6px 8px 3px;
}
.file-item {
  display: flex;
  align-items: center;
  gap: 7px;
  width: 100%;
  text-align: left;
  font: inherit;
  font-size: 12px;
  color: inherit;
  background: transparent;
  border: 1px solid transparent;
  border-radius: 6px;
  padding: 5px 8px;
  cursor: pointer;
}
.file-item:hover {
  background: var(--soda-menu-hover-bg, #343746);
}
.file-item.active {
  background: color-mix(in srgb, var(--soda-accent) 20%, var(--soda-menu-bg));
  border-color: color-mix(in srgb, var(--soda-accent) 45%, transparent);
}
.st-badge {
  width: 18px;
  height: 18px;
  border-radius: 4px;
  font-size: 10.5px;
  font-weight: 700;
  display: grid;
  place-items: center;
  flex: none;
}
.st-mod {
  background: rgba(232, 184, 92, 0.18);
  color: #e8b85c;
}
.st-add,
.st-new {
  background: rgba(98, 216, 189, 0.18);
  color: #62d8bd;
}
.st-del {
  background: rgba(242, 114, 125, 0.18);
  color: #f2727d;
}
.f-path {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.git-diff {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
}
.diff-head {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 7px 14px;
  border-bottom: 1px solid var(--soda-menu-border);
  font-size: 12px;
  flex: none;
}
.diff-tag {
  font-size: 11px;
  padding: 1px 7px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--soda-accent) 16%, transparent);
}
.diff-body {
  flex: 1;
  overflow: auto;
  font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
  font-size: 12px;
  line-height: 1.5;
  padding: 6px 0;
}
.d-line {
  padding: 0 14px;
  white-space: pre;
}
.d-add {
  background: rgba(93, 211, 158, 0.14);
  color: #9ef0c8;
}
.d-del {
  background: rgba(242, 114, 125, 0.14);
  color: #f8a5ad;
}
.d-hunk {
  background: color-mix(in srgb, var(--soda-accent) 14%, transparent);
  color: var(--soda-accent, #62d8bd);
  margin-top: 6px;
}
.d-meta {
  color: color-mix(in srgb, var(--soda-fg) 62%, transparent);
  font-weight: 600;
}
.muted-msg {
  padding: 12px 14px;
  font-size: 12px;
  color: color-mix(in srgb, var(--soda-fg) 68%, transparent);
  margin: 0;
}
.err-msg {
  padding: 12px 14px;
  font-size: 12px;
  color: var(--soda-warn-fg, #e3b85f);
  margin: 0;
}
</style>
