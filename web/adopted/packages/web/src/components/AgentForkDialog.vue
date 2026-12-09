<script setup lang="ts">
import { computed, inject, nextTick, onBeforeUnmount, ref, shallowRef, watch } from "vue";
import { LOCAL_MACHINE_ID } from "@sodashitsu/client-core";
import { NativeCompositionKey } from "../injection.js";
import { NativeFork, type ForkOwner, type ForkPreviewPair } from "../../../../../candidate/native-fork";
import { forkUnavailable, forkWorktreeUnavailable } from "../../../../../src/fork-messages";
import { worktreeBranch } from "../../../../../src/agent-fork";
import { useAgentForkStore } from "../store/agentFork.js";
import { useSessionStore } from "../store/session.js";
import { useMachinesStore } from "../store/machines.js";
import { useViewStore } from "../store/view.js";
import { stageText } from "./agentFork.js";

const view = useViewStore(), session = useSessionStore(), machines = useMachinesStore();
const native = inject(NativeCompositionKey, null), forkStore = useAgentForkStore();
const controller = native ? new NativeFork(native.client, forkStore) : null;
const dialogEl = ref<HTMLDialogElement | null>(null), firstEl = ref<HTMLElement | null>(null);
const ctx = computed(() => view.dialogContext?.kind === "agentFork" ? view.dialogContext : null);
const paneId = computed(() => ctx.value?.paneId ?? null);
const pair = ref<ForkPreviewPair | null>(null), previewError = ref<string | null>(null);
const targetKind = ref<"same" | "worktree">("same"), branch = ref(""), note = ref(true);
const submitting = ref(false), submitError = ref<string | null>(null), checkedBranch = ref<string | null>(null);
const run = computed(() => paneId.value ? forkStore.runs[paneId.value] : undefined);
const showRun = computed(() => run.value !== undefined && (run.value.mine || !run.value.finished));
const owner = shallowRef<ForkOwner | null>(null);
let seq = 0, debounce: ReturnType<typeof setTimeout> | undefined;
function retire(clear = false): void { seq++; clearTimeout(debounce); controller?.invalidate(); if (clear) pair.value = null; checkedBranch.value = null; }
function capture(id: string): ForkOwner | null {
  if (!native || machines.selectedId !== LOCAL_MACHINE_ID) return null;
  const target = native.conversationTarget(id), tab = session.panes.get(id)?.tabId;
  const workspace = tab && session.tabs.get(tab)?.workspaceId;
  const selection = [view.workspaceId, view.tabId, view.focusedPaneId], connection = native.client.localManagementConnection();
  if (!target || !tab || !workspace || target.pane.workspace_id !== workspace || !["claude", "codex", "muse", "copilot"].includes(target.source.kind)) return null;
  return { source: target.pane, connection, current: () => connection() && target.current() && machines.selectedId === LOCAL_MACHINE_ID &&
    ctx.value?.paneId === id && view.workspaceId === selection[0] && view.tabId === selection[1] && view.focusedPaneId === selection[2] &&
    session.panes.get(id)?.tabId === tab && session.tabs.get(tab)?.workspaceId === workspace };
}
async function loadPreview(branchName?: string): Promise<void> {
  const fixed = owner.value, my = ++seq;
  if (!fixed || !controller || !fixed.current()) return;
  try {
    if (branchName !== undefined) worktreeBranch(branchName);
    const result = await controller.preview(fixed, branchName);
    if (my !== seq || !fixed.current()) return;
    if (!result) { previewError.value = "確かめられませんでした。"; return; }
    pair.value = result; previewError.value = null; checkedBranch.value = branchName ?? null;
    if (branchName === undefined && result.worktree.status === 'available' && !branch.value) branch.value = result.worktree.suggested_branch;
  } catch { if (my === seq && fixed.current()) previewError.value = "確かめられませんでした。"; }
}
watch(() => view.dialogContext, (next, prev) => {
  retire(true);
  if (prev?.kind === 'agentFork' && (next?.kind !== 'agentFork' || next.paneId !== prev.paneId)) forkStore.forgetFinished(prev.paneId);
  owner.value = null;
  if (next?.kind === 'agentFork') {
    forkStore.forgetFinished(next.paneId); targetKind.value = 'same'; branch.value = ''; note.value = true;
    submitting.value = false; submitError.value = null; previewError.value = null;
    owner.value = capture(next.paneId);
    if (owner.value) void loadPreview(); else previewError.value = '現在のエージェントを確認できません。';
    const current = next;
    void nextTick(() => { if (view.dialogContext === current && dialogEl.value && !dialogEl.value.open) { dialogEl.value.showModal(); firstEl.value?.focus(); } });
  } else dialogEl.value?.close();
});
watch(branch, b => { if (targetKind.value !== 'worktree') return; retire(); if (b.trim()) debounce = setTimeout(() => void loadPreview(b.trim()), 250); });
watch(targetKind, k => { retire(); if (k === 'worktree' && branch.value.trim()) void loadPreview(branch.value.trim()); else void loadPreview(); });
watch([() => view.workspaceId, () => view.tabId, () => view.focusedPaneId, () => machines.selectedId, () => view.connectionState], () => { if (owner.value && !owner.value.current()) retire(); }, { flush: 'sync' });
onBeforeUnmount(() => retire(true));
const preview = computed(() => {
  const p = pair.value; if (!p) return null;
  const w = p.worktree, available = w.status === 'available';
  return { available: p.same.status === 'available', sessionHead: p.same.status === 'available' ? p.same.session_head : '',
    worktreeAvailable: available, sourceDir: available ? w.repo_root : null, targetPath: available ? w.checkout?.target_path : null,
    dirtyCount: available ? w.dirty_count : null, branchExists: available ? w.checkout?.branch_exists || w.checkout?.target_occupied : false };
});
const unavailable = computed(() => pair.value?.same.status === 'unavailable' ? forkUnavailable[pair.value.same.reason] : null);
const worktreeBlocked = computed(() => pair.value?.worktree.status === 'unavailable' ? forkWorktreeUnavailable[pair.value.worktree.reason] : null);
const branchExists = computed(() => targetKind.value === 'worktree' && !!preview.value?.branchExists && checkedBranch.value === branch.value.trim());
const branchPending = computed(() => targetKind.value === 'worktree' && checkedBranch.value !== branch.value.trim());
const canConfirm = computed(() => !!owner.value?.current() && !!pair.value && !!controller?.valid(pair.value) && !submitting.value && (targetKind.value === 'same' ? pair.value.same.status === 'available' :
  pair.value.worktree.status === 'available' && !!pair.value.worktree.checkout && pair.value.worktree.first_notice_available !== null && !branchExists.value && !branchPending.value));
const noteDisabledReason = computed(() => pair.value?.worktree.status === 'available' && pair.value.worktree.first_notice_available === false ? 'パスに、送れない文字（制御文字・長すぎる）が含まれるため、最初の知らせは送れません。' : null);
const sourceName = computed(() => { const p = paneId.value ? session.panes.get(paneId.value) : undefined; return p?.agent?.name || p?.label || p?.title || (paneId.value ?? '').slice(0, 8); });
async function confirm(): Promise<void> {
  const fixed = owner.value, p = pair.value; if (!fixed || !p || !controller || !canConfirm.value) return;
  submitting.value = true; const my = seq;
  await controller.start(fixed, p, targetKind.value === 'same' ? null : branch.value.trim(), note.value && !noteDisabledReason.value);
  if (my === seq) submitting.value = false;
}
function cancel(): void { view.closeDialog(); }
function onNativeCancel(ev: Event): void { ev.preventDefault(); cancel(); }
function dismissRun(): void { view.closeDialog(); }
</script>

<template>
  <dialog ref="dialogEl" class="fork-dialog" aria-labelledby="fork-dialog-title" @cancel="onNativeCancel" @click.self="cancel">
    <h2 id="fork-dialog-title" class="fork-dialog-title">会話を fork する<span class="fork-dialog-source">（{{ sourceName }}）</span></h2>

    <!-- 進み具合・結果 -->
    <div v-if="showRun && run" class="fork-run" data-fork-run>
      <p class="fork-run-stage" role="status" aria-live="polite" :data-fork-stage="run.stage">{{ stageText(run.stage) }}</p>
      <p v-if="run.name" class="fork-run-line">新しいエージェント: {{ run.name }}</p>
      <p v-if="run.worktreePath" class="fork-run-line">作成先: <span class="fork-path">{{ run.worktreePath }}</span></p>
      <p v-if="run.noteMessage" class="fork-run-note" data-fork-note :data-fork-note-status="run.noteStatus">{{ run.noteMessage }}</p>
      <p v-if="run.stage === 'failed'" class="fork-error" role="alert" data-fork-failed>
        {{ run.message ?? "fork に失敗しました。" }}
        <template v-if="run.created?.worktreePath || run.created?.paneId">
          <br />残ったもの: <span v-if="run.created?.worktreePath" class="fork-path">{{ run.created.worktreePath }}</span
          ><span v-if="run.created?.paneId">（新しい pane は残してあります）</span>
        </template>
      </p>
      <p v-if="!run.finished" class="fork-hint">閉じても、裏で続きます。終わったらお知らせします。</p>
      <div class="fork-actions">
        <button data-assistant-action type="button" class="fork-primary" @click="dismissRun">{{ run.finished ? "閉じる" : "閉じる（裏で続けます）" }}</button>
      </div>
    </div>

    <!-- 確定の前 -->
    <form v-else method="dialog" @submit.prevent="confirm">
      <p v-if="previewError" class="fork-error" role="alert">{{ previewError }}</p>
      <p v-else-if="preview === null" class="fork-hint" role="status">確かめています…</p>
      <p v-else-if="unavailable" class="fork-error" role="alert" data-fork-unavailable>{{ unavailable }}</p>
      <template v-else-if="preview">
        <p class="fork-hint">元のエージェントは止まりません。会話（とモデル）を引き継いだエージェントを、もう 1 つ起こします。<span v-if="preview.sessionHead">　会話: <code>{{ preview.sessionHead }}…</code></span></p>
        <fieldset class="fork-fieldset">
          <legend>行き先</legend>
          <label class="fork-radio"><input ref="firstEl" v-model="targetKind" type="radio" value="same" name="fork-target" data-fork-target="same" />同じフォルダの新しい pane</label>
          <label class="fork-radio" :class="{ 'fork-disabled': worktreeBlocked !== null }">
            <input v-model="targetKind" type="radio" value="worktree" name="fork-target" data-fork-target="worktree" :disabled="worktreeBlocked !== null" />新しい worktree（新しいブランチ）
          </label>
          <p v-if="worktreeBlocked" class="fork-hint" data-fork-worktree-blocked>{{ worktreeBlocked }}</p>
        </fieldset>

        <template v-if="targetKind === 'worktree'">
          <label class="fork-label">
            <span>ブランチ名</span>
            <input v-model="branch" type="text" class="fork-input" data-fork-branch :aria-invalid="branchExists" aria-describedby="fork-branch-msg" />
          </label>
          <p id="fork-branch-msg" class="fork-branch-msg" :class="{ 'fork-error': branchExists }" role="status" data-fork-branch-msg>
            <template v-if="branchExists">そのブランチ名は既にあります。別の名前にしてください。</template>
            <template v-else-if="branch.trim() === ''">ブランチ名を入れてください。</template>
          </p>
          <p class="fork-run-line"><span class="fork-label-text">作成先</span> <span class="fork-path" data-fork-target-path>{{ branchPending ? "（確認中）" : preview.targetPath ?? "（ブランチ名を入れると出ます）" }}</span></p>
          <p v-if="preview.sourceDir" class="fork-run-line"><span class="fork-label-text">元のフォルダ</span> <span class="fork-path">{{ preview.sourceDir }}</span></p>
          <p v-if="preview.dirtyCount !== null && preview.dirtyCount > 0" class="fork-warn" data-fork-dirty>
            元のフォルダに、コミットしていない変更が {{ preview.dirtyCount }} 件あります。新しい worktree には<strong>来ません</strong>（<code>.gitignore</code> されたファイルも同じです）。
          </p>
          <label class="fork-check" :class="{ 'fork-disabled': noteDisabledReason !== null }">
            <input v-model="note" type="checkbox" data-fork-note-check :disabled="noteDisabledReason !== null" />最初の知らせを送る（元のフォルダのファイルを変更しないよう伝えます）
          </label>
          <p v-if="noteDisabledReason" class="fork-hint">{{ noteDisabledReason }}</p>
        </template>

        <p class="fork-hint" data-fork-notinherited>引き継がれないもの: 権限のモード（新しい会話は既定）・追加したフォルダ（<code>--add-dir</code>）。長い会話の fork は、起動に時間と費用がかかります。</p>
        <p v-if="submitError" class="fork-error" role="alert" data-fork-submit-error>{{ submitError }}</p>
      </template>

      <div class="fork-actions">
        <button data-assistant-action type="button" @click="cancel">取りやめ</button>
        <button data-assistant-action type="submit" class="fork-primary" :disabled="!canConfirm" data-fork-submit>{{ submitting ? "起動しています…" : "fork する" }}</button>
      </div>
    </form>
  </dialog>
</template>

<style scoped>
.fork-dialog {
  box-shadow: var(--soda-shape-shadow, none);
  border: 1px solid var(--soda-menu-border, #44475a);
  background: var(--soda-menu-bg, #282a36);
  color: var(--soda-menu-fg, #f8f8f2);
  border-radius: var(--soda-shape-radius);
  min-width: 30em;
  max-width: min(44em, 92vw);
  padding: var(--soda-shape-pad, 1em);
}
.fork-dialog::backdrop {
  background: var(--soda-backdrop, rgba(0, 0, 0, 0.4));
}
.fork-dialog-title {
  margin: 0 0 0.6em;
  font-size: 1.05em;
}
.fork-dialog-source {
  font-weight: normal;
  opacity: 0.75;
}
.fork-fieldset {
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: var(--soda-shape-radius);
  margin: 0.6em 0;
  padding: 0.4em 0.8em 0.6em;
}
.fork-radio,
.fork-check {
  display: flex;
  align-items: center;
  gap: 0.5em;
  margin: 0.3em 0;
}
.fork-label {
  display: flex;
  flex-direction: column;
  gap: 0.3em;
  margin-top: 0.6em;
}
.fork-input {
  font: inherit;
  padding: 0.3em 0.5em;
}
.fork-input[aria-invalid="true"] {
  border-color: var(--soda-error-fg, #ff5555);
}
.fork-run-line,
.fork-run-note {
  margin: 0.4em 0 0;
  font-size: 0.9em;
}
.fork-label-text {
  opacity: 0.75;
}
.fork-path {
  overflow-wrap: anywhere;
  font-family: var(--soda-mono, monospace);
  font-size: 0.9em;
}
.fork-hint {
  margin: 0.6em 0 0;
  font-size: 0.85em;
  opacity: 0.8;
}
.fork-warn {
  margin: 0.6em 0 0;
  font-size: 0.9em;
  color: var(--soda-warn-fg, #ffb86c);
}
.fork-error {
  margin: 0.6em 0 0;
  color: var(--soda-error-fg, #ff5555);
}
.fork-branch-msg {
  margin: 0.3em 0 0;
  font-size: 0.85em;
  min-height: 1.2em;
}
/* 選べない行（無効な部品。`uiTokens.test.ts` の薄さの検査は `:disabled` を除く） */
.fork-radio:has(input:disabled),
.fork-check:has(input:disabled) {
  opacity: 0.55;
}
.fork-run-stage {
  margin: 0.2em 0 0.4em;
  font-weight: bold;
}
.fork-actions {
  display: flex;
  justify-content: flex-end;
  gap: 0.5em;
  margin-top: 1em;
}
/* 押せる部品の高さ（20261008-ui-style。クラシックでは変数が無く、何もしない） */
.fork-dialog button,
.fork-dialog input:not([type="checkbox"]):not([type="radio"]) {
  min-height: var(--soda-shape-control-h, auto);
}
</style>
