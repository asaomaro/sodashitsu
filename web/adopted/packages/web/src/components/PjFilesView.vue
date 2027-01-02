<script setup lang="ts">
import { computed, inject, onMounted, ref, watch } from "vue";
import { NativeCompositionKey } from "../injection.js";
import { pjOpenFileRequest } from "../store/pjPanel.js";
import type { FileEntry, FileMatch, FileRead } from "../../../../../src/files.js";

const props = defineProps<{ workspaceId: string; projectDir: string }>();
const native = inject(NativeCompositionKey, null);

interface TreeRow {
  path: string;
  name: string;
  kind: "directory" | "file";
  depth: number;
}

const scopeId = ref<string | null>(null);
const entriesByDir = ref<Record<string, FileEntry[]>>({});
const expandedDirs = ref<Set<string>>(new Set());
const loadingTree = ref(false);
const treeError = ref("");

const query = ref("");
const searchMode = ref<"name" | "text">("name");
const caseSensitive = ref(false);
const searching = ref(false);
const matches = ref<FileMatch[]>([]);
const searchActive = ref(false);

const activePath = ref("");
const currentDoc = ref<FileRead | null>(null);
const draftText = ref("");
const editing = ref(false);
const loadingFile = ref(false);
const saving = ref(false);
const fileError = ref("");
const fileMessage = ref("");

const dirty = computed(() => editing.value && currentDoc.value !== null && draftText.value !== currentDoc.value.text);
const codeLines = computed(() => (currentDoc.value ? currentDoc.value.text.split("\n") : []));

async function ensureScope(): Promise<string> {
  if (!native) throw new Error("接続が利用できません");
  if (scopeId.value) return scopeId.value;
  const res = await native.client.fileScope(props.workspaceId);
  scopeId.value = res.scope_id;
  return res.scope_id;
}

async function loadDir(dirPath: string): Promise<void> {
  if (!native) return;
  try {
    const sid = await ensureScope();
    const res = await native.client.fileList(sid, dirPath);
    entriesByDir.value = { ...entriesByDir.value, [dirPath]: res.entries };
  } catch (e) {
    treeError.value = e instanceof Error ? e.message : "ファイル一覧を取得できませんでした";
  }
}

async function initTree(): Promise<void> {
  scopeId.value = null;
  entriesByDir.value = {};
  expandedDirs.value = new Set();
  treeError.value = "";
  loadingTree.value = true;
  try {
    await loadDir("");
  } finally {
    loadingTree.value = false;
  }
}

async function toggleDir(dirPath: string): Promise<void> {
  const next = new Set(expandedDirs.value);
  if (next.has(dirPath)) {
    next.delete(dirPath);
    expandedDirs.value = next;
    return;
  }
  next.add(dirPath);
  expandedDirs.value = next;
  if (!(dirPath in entriesByDir.value)) {
    await loadDir(dirPath);
  }
}

const flatRows = computed<TreeRow[]>(() => {
  const out: TreeRow[] = [];
  function walk(dir: string, depth: number) {
    const list = entriesByDir.value[dir] ?? [];
    for (const item of list) {
      const full = dir ? `${dir}/${item.name}` : item.name;
      out.push({ path: full, name: item.name, kind: item.kind, depth });
      if (item.kind === "directory" && expandedDirs.value.has(full)) {
        walk(full, depth + 1);
      }
    }
  }
  walk("", 0);
  return out;
});

async function runSearch(): Promise<void> {
  const q = query.value.trim();
  if (!q) {
    searchActive.value = false;
    matches.value = [];
    return;
  }
  searching.value = true;
  searchActive.value = true;
  treeError.value = "";
  try {
    const sid = await ensureScope();
    const res = await native!.client.fileSearch(sid, "", q, searchMode.value, caseSensitive.value);
    matches.value = res.matches;
  } catch (e) {
    treeError.value = e instanceof Error ? e.message : "検索できませんでした";
    matches.value = [];
  } finally {
    searching.value = false;
  }
}

function clearSearch(): void {
  query.value = "";
  searchActive.value = false;
  matches.value = [];
}

async function openFile(filePath: string): Promise<void> {
  if (dirty.value && !window.confirm("未保存の変更があります。破棄して別のファイルを開きますか？")) return;
  activePath.value = filePath;
  editing.value = false;
  fileError.value = "";
  fileMessage.value = "";
  loadingFile.value = true;
  try {
    const sid = await ensureScope();
    const doc = await native!.client.fileRead(sid, filePath);
    currentDoc.value = doc;
    draftText.value = doc.text;
  } catch (e) {
    currentDoc.value = null;
    fileError.value = e instanceof Error ? e.message : "ファイルを読み込めませんでした";
  } finally {
    loadingFile.value = false;
  }
}

function startEdit(): void {
  if (!currentDoc.value?.writable) return;
  draftText.value = currentDoc.value.text;
  editing.value = true;
  fileMessage.value = "";
  fileError.value = "";
}

function cancelEdit(): void {
  if (currentDoc.value) draftText.value = currentDoc.value.text;
  editing.value = false;
  fileError.value = "";
}

async function saveFile(): Promise<void> {
  if (!currentDoc.value || !native || saving.value) return;
  saving.value = true;
  fileError.value = "";
  fileMessage.value = "";
  try {
    const res = await native.client.fileSave(currentDoc.value.document_id, draftText.value);
    if (res.state === "saved") {
      fileMessage.value = "保存しました";
      editing.value = false;
      await openFile(currentDoc.value.path);
    } else {
      fileError.value = `保存できませんでした (${res.error ?? res.state})`;
    }
  } catch (e) {
    fileError.value = e instanceof Error ? e.message : "保存中にエラーが発生しました";
  } finally {
    saving.value = false;
  }
}

function onEditorKeydown(ev: KeyboardEvent): void {
  if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === "s") {
    ev.preventDefault();
    if (dirty.value) void saveFile();
  }
}

watch(() => [props.workspaceId, props.projectDir], () => {
  activePath.value = "";
  currentDoc.value = null;
  editing.value = false;
  clearSearch();
  void initTree();
});
watch(
  () => pjOpenFileRequest.value,
  (req) => {
    if (req?.path) void openFile(req.path);
  },
);
onMounted(async () => {
  await initTree();
  if (pjOpenFileRequest.value?.path) {
    void openFile(pjOpenFileRequest.value.path);
  }
});
</script>

<template>
  <div class="pj-files" data-pj-files-view>
    <!-- Left: Explorer & Search -->
    <aside class="files-sidebar">
      <form class="search-box" @submit.prevent="runSearch">
        <div class="search-input-row">
          <input
            v-model="query"
            type="search"
            :placeholder="searchMode === 'name' ? 'ファイル名で検索…' : 'ファイル内を grep…'"
          />
          <button type="submit" class="icon-btn" :disabled="searching" title="検索">検索</button>
          <button v-if="searchActive" type="button" class="icon-btn" title="クリア" @click="clearSearch">×</button>
        </div>
        <div class="search-opts">
          <div class="seg-mini">
            <button type="button" :aria-pressed="searchMode === 'name'" @click="searchMode = 'name'">ファイル名</button>
            <button type="button" :aria-pressed="searchMode === 'text'" @click="searchMode = 'text'">本文 grep</button>
          </div>
          <label class="opt-check"><input v-model="caseSensitive" type="checkbox" />Aa</label>
          <button type="button" class="icon-btn" title="再読込" @click="initTree">更新</button>
        </div>
      </form>

      <p v-if="treeError" class="err-msg" role="alert">{{ treeError }}</p>
      <p v-if="loadingTree || searching" class="status-msg">{{ searching ? "検索中…" : "読み込み中…" }}</p>

      <!-- Search Results -->
      <div v-if="searchActive" class="tree-scroll">
        <button
          v-for="(m, idx) in matches"
          :key="m.path + ':' + m.line + ':' + idx"
          type="button"
          class="match-row"
          :class="{ active: activePath === m.path }"
          @click="openFile(m.path)"
        >
          <span class="match-path">{{ m.path }}<small v-if="m.line !== null">:{{ m.line }}</small></span>
          <span v-if="m.snippet" class="match-snippet">{{ m.snippet }}</span>
        </button>
        <p v-if="!searching && matches.length === 0" class="status-msg">一致する項目がありません。</p>
      </div>

      <!-- Hierarchical File Tree -->
      <div v-else class="tree-scroll" role="tree" aria-label="PJ ファイル一覧">
        <button
          v-for="row in flatRows"
          :key="row.path"
          type="button"
          class="tree-row"
          :class="{ active: activePath === row.path, dir: row.kind === 'directory' }"
          :style="{ paddingLeft: 10 + row.depth * 14 + 'px' }"
          @click="row.kind === 'directory' ? toggleDir(row.path) : openFile(row.path)"
        >
          <span v-if="row.kind === 'directory'" class="chev">{{ expandedDirs.has(row.path) ? "▾" : "▸" }}</span>
          <svg v-if="row.kind === 'directory'" viewBox="0 0 16 16" width="13" height="13" class="f-icon" aria-hidden="true">
            <path d="M2 4.5A1.2 1.2 0 0 1 3.2 3.3h3.2l1.2 1.4h5.2A1.2 1.2 0 0 1 14 5.9v5.6a1.2 1.2 0 0 1-1.2 1.2H3.2A1.2 1.2 0 0 1 2 11.5v-7Z" fill="none" stroke="currentColor" stroke-width="1.3" />
          </svg>
          <svg v-else viewBox="0 0 16 16" width="13" height="13" class="f-icon file-ic" aria-hidden="true">
            <path d="M4 2.2h5.2L12.8 5.8v8A1 1 0 0 1 11.8 14.8H4A1 1 0 0 1 3 13.8V3.2A1 1 0 0 1 4 2.2Z" fill="none" stroke="currentColor" stroke-width="1.2" />
          </svg>
          <span class="tree-name">{{ row.name }}</span>
        </button>
      </div>
    </aside>

    <!-- Right: Code Viewer & Editor -->
    <main class="file-viewer">
      <div v-if="!activePath" class="viewer-empty">
        <p>左のツリーからファイルを選択すると、内容の閲覧・編集ができます。</p>
      </div>
      <template v-else>
        <header class="viewer-head">
          <div class="viewer-path">
            <code>{{ activePath }}</code>
            <span v-if="dirty" class="dirty-pill">● 未保存</span>
            <span v-if="fileMessage" class="ok-pill">{{ fileMessage }}</span>
          </div>
          <div class="viewer-actions">
            <template v-if="editing">
              <button type="button" class="act-btn primary" :disabled="!dirty || saving" @click="saveFile">
                {{ saving ? "保存中…" : "保存 (Ctrl+S)" }}
              </button>
              <button type="button" class="act-btn" :disabled="saving" @click="cancelEdit">キャンセル</button>
            </template>
            <template v-else>
              <button v-if="currentDoc?.writable" type="button" class="act-btn" @click="startEdit">編集</button>
              <button type="button" class="act-btn" @click="openFile(activePath)">再読込</button>
            </template>
          </div>
        </header>

        <p v-if="fileError" class="err-msg pad" role="alert">{{ fileError }}</p>
        <p v-if="loadingFile" class="status-msg pad">ファイルを読み込み中…</p>

        <textarea
          v-else-if="editing"
          v-model="draftText"
          class="code-editor"
          spellcheck="false"
          @keydown="onEditorKeydown"
        />
        <div v-else-if="currentDoc" class="code-viewer">
          <table class="code-table">
            <tbody>
              <tr v-for="(line, i) in codeLines" :key="i">
                <td class="ln">{{ i + 1 }}</td>
                <td class="code">{{ line || " " }}</td>
              </tr>
            </tbody>
          </table>
        </div>
      </template>
    </main>
  </div>
</template>

<style scoped>
.pj-files {
  display: flex;
  flex: 1;
  min-width: 0;
  min-height: 0;
  background: var(--soda-bg, #1e1f29);
  color: var(--soda-fg, #f8f8f2);
}
.files-sidebar {
  width: 270px;
  flex: none;
  display: flex;
  flex-direction: column;
  border-right: 1px solid var(--soda-menu-border, #44475a);
  background: color-mix(in srgb, var(--soda-menu-bg, #282a36) 55%, var(--soda-bg, #1e1f29));
  min-height: 0;
}
.search-box {
  padding: 10px;
  border-bottom: 1px solid var(--soda-menu-border, #44475a);
  display: grid;
  gap: 6px;
}
.search-input-row {
  display: flex;
  gap: 4px;
}
.search-input-row input {
  flex: 1;
  min-width: 0;
  font: inherit;
  font-size: 12px;
  color: inherit;
  background: var(--soda-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 6px;
  padding: 4px 8px;
}
.search-opts {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
}
.seg-mini {
  display: inline-flex;
  background: var(--soda-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 6px;
  padding: 1px;
}
.seg-mini button {
  font: inherit;
  font-size: 10.5px;
  color: color-mix(in srgb, var(--soda-fg) 72%, transparent);
  background: transparent;
  border: 0;
  border-radius: 5px;
  padding: 2px 7px;
  cursor: pointer;
}
.seg-mini button[aria-pressed="true"] {
  background: color-mix(in srgb, var(--soda-accent) 24%, var(--soda-menu-bg));
  color: var(--soda-fg);
  font-weight: 600;
}
.opt-check {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  font-size: 11px;
  cursor: pointer;
}
.icon-btn,
.act-btn {
  font: inherit;
  font-size: 11.5px;
  color: inherit;
  background: var(--soda-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 6px;
  padding: 3px 8px;
  cursor: pointer;
}
.act-btn.primary {
  border-color: var(--soda-accent);
  background: color-mix(in srgb, var(--soda-accent) 20%, var(--soda-bg));
  font-weight: 600;
}
.tree-scroll {
  flex: 1;
  overflow-y: auto;
  padding: 6px 4px;
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.tree-row,
.match-row {
  display: flex;
  align-items: center;
  gap: 6px;
  width: 100%;
  text-align: left;
  font: inherit;
  font-size: 12px;
  color: inherit;
  background: transparent;
  border: 1px solid transparent;
  border-radius: 6px;
  padding: 4px 8px;
  cursor: pointer;
}
.match-row {
  flex-direction: column;
  align-items: flex-start;
  gap: 2px;
  padding: 6px 8px;
}
.tree-row:hover,
.match-row:hover {
  background: var(--soda-menu-hover-bg, #343746);
}
.tree-row.active,
.match-row.active {
  background: color-mix(in srgb, var(--soda-accent) 20%, var(--soda-menu-bg));
  border-color: color-mix(in srgb, var(--soda-accent) 45%, transparent);
}
.chev {
  width: 10px;
  font-size: 10px;
  opacity: 0.7;
  flex: none;
}
.f-icon {
  flex: none;
  color: var(--soda-accent, #62d8bd);
}
.f-icon.file-ic {
  color: color-mix(in srgb, var(--soda-fg) 62%, transparent);
  margin-left: 10px;
}
.tree-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.match-path {
  font-weight: 600;
  word-break: break-all;
}
.match-snippet {
  font-family: ui-monospace, Consolas, monospace;
  font-size: 11px;
  opacity: 0.75;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  max-width: 100%;
}
.file-viewer {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
}
.viewer-empty {
  flex: 1;
  display: grid;
  place-items: center;
  color: color-mix(in srgb, var(--soda-fg) 65%, transparent);
  font-size: 13px;
}
.viewer-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 7px 14px;
  border-bottom: 1px solid var(--soda-menu-border);
  background: color-mix(in srgb, var(--soda-menu-bg) 50%, var(--soda-bg));
  flex: none;
}
.viewer-path {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  font-size: 12.5px;
}
.viewer-path code {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.dirty-pill {
  font-size: 11px;
  color: var(--soda-warn-fg, #e3b85f);
}
.ok-pill {
  font-size: 11px;
  color: var(--soda-accent, #62d8bd);
}
.viewer-actions {
  display: flex;
  gap: 6px;
  flex: none;
}
.code-viewer {
  flex: 1;
  overflow: auto;
  font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
  font-size: 12.5px;
  line-height: 1.55;
}
.code-table {
  width: 100%;
  border-collapse: collapse;
}
.code-table .ln {
  width: 44px;
  text-align: right;
  padding: 0 10px 0 6px;
  color: color-mix(in srgb, var(--soda-fg) 40%, transparent);
  user-select: none;
  vertical-align: top;
  border-right: 1px solid color-mix(in srgb, var(--soda-menu-border) 50%, transparent);
}
.code-table .code {
  padding: 0 12px;
  white-space: pre;
}
.code-editor {
  flex: 1;
  width: 100%;
  border: 0;
  padding: 12px 14px;
  background: var(--soda-bg);
  color: var(--soda-fg);
  font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
  font-size: 12.5px;
  line-height: 1.55;
  resize: none;
  box-sizing: border-box;
}
.code-editor:focus {
  outline: none;
}
.err-msg {
  color: var(--soda-warn-fg, #e3b85f);
  font-size: 12px;
  margin: 6px 10px;
}
.status-msg {
  font-size: 12px;
  color: color-mix(in srgb, var(--soda-fg) 68%, transparent);
  margin: 8px 10px;
}
.pad {
  margin: 12px 14px;
}
</style>
