<script setup lang="ts">
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  ref,
  shallowRef,
  watch,
} from "vue";
import { OperationError, type Client, type Phase } from "../client";
import {
  ScheduleController,
  formatScheduleTime,
  parseScheduleTime,
  scheduleDraft,
  type ScheduleDraft,
  type ScheduleJob,
} from "../schedules";
import type { GraphWorkspace } from "../agent-graph";
import type { UUID } from "../protocol";

const props = defineProps<{ client: Client; phase: Phase }>();
const emit = defineEmits<{ close: [] }>();
const dialog = ref<HTMLDialogElement>(),
  heading = ref<HTMLElement>();
const revision = ref(0),
  controller = shallowRef<ScheduleController | null>(null);
const graph = shallowRef<GraphWorkspace[]>([]),
  graphError = ref("");
const selected = ref<UUID | null>(null),
  runSelected = ref<UUID | null>(null);
const editId = ref<UUID | null>(null),
  editing = ref(false),
  confirmDelete = ref<UUID | null>(null);
const message = ref(""),
  uncertain = ref(""),
  label = ref(""),
  enabled = ref(true),
  action = ref<"agent" | "command">("command");
const target = ref(""),
  body = ref(""),
  trigger = ref<"once" | "interval">("once");
const date = ref(""),
  every = ref(60),
  timeout = ref(600);
let originalMs = 0,
  generation = 0,
  editGeneration = 0,
  disposed = false;
const ready = computed(() => props.phase === "ready");
const scheduleDocument = computed(() => {
  void revision.value;
  return controller.value?.document ?? null;
});
const jobs = computed(() => scheduleDocument.value?.jobs ?? []);
const runs = computed(() =>
  (scheduleDocument.value?.runs ?? []).filter(
    (row) =>
      (!selected.value || row.job_id === selected.value) &&
      (!runSelected.value || row.id === runSelected.value),
  ),
);
const targets = computed(() =>
  action.value === "command"
    ? graph.value.map((w) => ({
        id: w.workspace_id,
        label: w.label || w.workspace_id.slice(0, 8),
      }))
    : graph.value.flatMap((w) =>
        w.tabs.flatMap((t) =>
          t.panes
            .filter(
              (p) =>
                p.kind === "terminal" &&
                p.run_id &&
                (p.agent === "claude" || p.agent === "codex"),
            )
            .map((p) => ({
              id: p.pane_id,
              label: `${w.label} · ${p.label || p.pane_id.slice(0, 8)} (${p.agent === "claude" ? "Claude Code" : "Codex"})`,
            })),
        ),
      ),
);
const selectedTargetExists = computed(() =>
  targets.value.some((row) => row.id === target.value),
);
const error = computed(() => {
  void revision.value;
  return (
    message.value ||
    (controller.value?.error
      ? "予約を取得できませんでした。更新してください。"
      : "") ||
    graphError.value
  );
});
function busy(
  id: string,
  operation: "create" | "update" | "remove" | "run",
): boolean {
  void revision.value;
  return controller.value?.busy(id, operation) ?? false;
}
function when(ms: number | null): string {
  return ms === null ? "—" : new Date(ms).toLocaleString();
}
function begin(job?: ScheduleJob) {
  editGeneration++;
  editId.value = job?.id ?? null;
  label.value = job?.draft.label ?? "";
  enabled.value = job?.draft.enabled ?? true;
  action.value =
    job?.draft.action.kind ??
    (graph.value.some((w) =>
      w.tabs.some((t) =>
        t.panes.some(
          (p) =>
            p.kind === "terminal" &&
            p.run_id &&
            (p.agent === "claude" || p.agent === "codex"),
        ),
      ),
    )
      ? "agent"
      : "command");
  const a = job?.draft.action;
  target.value = a ? (a.kind === "agent" ? a.pane_id : a.workspace_id) : "";
  body.value = a ? (a.kind === "agent" ? a.text : a.command) : "";
  trigger.value = job?.draft.trigger.kind ?? "once";
  const t = job?.draft.trigger;
  originalMs = t
    ? t.kind === "once"
      ? t.at_ms
      : t.start_ms
    : Date.now() + 300_000;
  date.value = formatScheduleTime(originalMs);
  every.value = t?.kind === "interval" ? t.every_minutes : 60;
  timeout.value = job?.draft.timeout_seconds ?? 600;
  editing.value = true;
  message.value = "";
}
function changeAction() {
  target.value = "";
}
function draft(): ScheduleDraft {
  const at = parseScheduleTime(date.value, originalMs);
  if (!selectedTargetExists.value)
    throw new Error("対象を選び直してください。");
  return scheduleDraft({
    label: label.value,
    enabled: enabled.value,
    timeout_seconds: timeout.value,
    trigger:
      trigger.value === "once"
        ? { kind: "once", at_ms: at }
        : { kind: "interval", start_ms: at, every_minutes: every.value },
    action:
      action.value === "agent"
        ? { kind: "agent", pane_id: target.value as UUID, text: body.value }
        : {
            kind: "command",
            workspace_id: target.value as UUID,
            command: body.value,
          },
  });
}
function errorText(error: unknown): string {
  if (error instanceof OperationError && error.code === "outcome_unknown")
    return "受付結果を確認できませんでした。一覧と履歴を確認してください。";
  if (error instanceof OperationError)
    return "操作を完了できませんでした。入力と接続を確認してください。";
  return "入力を確認してください。";
}
function operationFailed(owner: ScheduleController, error: unknown): void {
  if (disposed) return;
  if (error instanceof OperationError && error.code === "outcome_unknown") {
    uncertain.value =
      "受付結果を確認できませんでした。一覧と履歴を確認してください。";
  } else if (controller.value === owner) {
    message.value = errorText(error);
  }
}
async function save() {
  const owner = controller.value,
    id = editId.value,
    edit = editGeneration;
  if (!owner || !ready.value || busy(id ?? "new", id ? "update" : "create"))
    return;
  try {
    const value = draft();
    if (id) await owner.update(id, value);
    else await owner.create(value);
    if (
      controller.value === owner &&
      editGeneration === edit &&
      editing.value
    ) {
      editing.value = false;
      message.value = "";
    }
  } catch (error) {
    operationFailed(owner, error);
  }
}
async function toggle(job: ScheduleJob) {
  const owner = controller.value;
  if (!owner || busy(job.id, "update")) return;
  try {
    await owner.update(job.id, { ...job.draft, enabled: !job.draft.enabled });
  } catch (error) {
    operationFailed(owner, error);
  }
}
async function run(job: ScheduleJob) {
  const owner = controller.value;
  if (!owner || busy(job.id, "run")) return;
  try {
    const receipt = await owner.run(job.id);
    if (owner === controller.value) {
      selected.value = job.id;
      runSelected.value = receipt.id;
      message.value = "";
    }
  } catch (error) {
    operationFailed(owner, error);
  }
}
async function remove(id: UUID) {
  const owner = controller.value;
  if (!owner || busy(id, "remove")) return;
  confirmDelete.value = null;
  try {
    await owner.remove(id);
    if (owner === controller.value) message.value = "";
  } catch (error) {
    operationFailed(owner, error);
  }
}
async function loadTargets(g: number) {
  try {
    const rows = await props.client.graphLocal(
      () => !disposed && generation === g && ready.value,
    );
    if (!disposed && generation === g) {
      graph.value = rows;
      graphError.value = "";
    }
  } catch {
    if (!disposed && generation === g)
      graphError.value = "対象を確認できませんでした。";
  }
}
function reset() {
  generation++;
  controller.value?.dispose();
  controller.value = null;
  graph.value = [];
}
function start() {
  reset();
  if (!ready.value || disposed) return;
  const g = generation;
  const owner = new ScheduleController(props.client, () => {
    if (controller.value === owner) revision.value++;
  });
  controller.value = owner;
  void owner.start();
  void loadTargets(g);
}
function refresh() {
  controller.value?.refresh();
  void loadTargets(generation);
}
function keyboard(event: KeyboardEvent) {
  if (event.isComposing && event.key === "Escape") {
    event.preventDefault();
    return;
  }
  if (event.key !== "Tab") return;
  const stops = [
    ...(dialog.value?.querySelectorAll<HTMLElement>(
      "button:not(:disabled),input:not(:disabled),select:not(:disabled),textarea:not(:disabled)",
    ) ?? []),
  ];
  const at = stops.indexOf(document.activeElement as HTMLElement);
  if (
    (event.shiftKey && at <= 0) ||
    (!event.shiftKey && (at < 0 || at === stops.length - 1))
  ) {
    event.preventDefault();
    (event.shiftKey ? stops.at(-1) : stops[0])?.focus();
  }
}
watch(
  () => props.phase,
  () => start(),
);
onMounted(async () => {
  await nextTick();
  dialog.value?.showModal();
  heading.value?.focus();
  start();
});
onBeforeUnmount(() => {
  disposed = true;
  reset();
  dialog.value?.close();
});
</script>

<template>
  <dialog
    ref="dialog"
    class="extension-manager schedule-manager"
    aria-labelledby="schedule-title"
    @cancel.prevent="emit('close')"
    @keydown="keyboard"
    @keydown.stop
    @keyup.stop
    @paste.stop
    @wheel.stop
  >
    <div class="extension-header">
      <h2 id="schedule-title" ref="heading" tabindex="-1">処理の予約</h2>
      <button type="button" @click="emit('close')">閉じる</button>
    </div>
    <div class="schedule-actions">
      <button type="button" :disabled="!ready" @click="begin()">
        予約を登録</button
      ><button type="button" :disabled="!ready" @click="refresh">更新</button>
    </div>
    <div v-if="uncertain" role="alert">
      <p>{{ uncertain }}</p>
      <button type="button" @click="uncertain = ''">確認</button>
    </div>
    <p v-if="error" role="alert">{{ error }}</p>
    <form v-if="editing" class="schedule-editor" @submit.prevent="save">
      <label>名前<input v-model="label" required maxlength="200" /></label>
      <label
        >実行内容<select v-model="action" @change="changeAction">
          <option value="agent">エージェントへの指示</option>
          <option value="command">コマンド実行</option>
        </select></label
      >
      <label
        >{{ action === "agent" ? "対象ペイン" : "実行先ワークスペース"
        }}<select v-model="target" required>
          <option value="" disabled>選択してください</option>
          <option v-if="target && !selectedTargetExists" :value="target">
            {{ target.slice(0, 8) }}（現在選べません）
          </option>
          <option v-for="item in targets" :key="item.id" :value="item.id">
            {{ item.label }}
          </option>
        </select></label
      >
      <label
        >実行方式<select v-model="trigger">
          <option value="once">日時を指定して一回</option>
          <option value="interval">間隔を指定して繰り返し</option>
        </select></label
      >
      <label
        >{{ trigger === "once" ? "実行日時" : "最初の実行日時"
        }}<input v-model="date" type="datetime-local" required
      /></label>
      <label v-if="trigger === 'interval'"
        >間隔（分）<input
          v-model.number="every"
          type="number"
          min="1"
          max="525600"
          required
      /></label>
      <label
        >実行の上限（秒）<input
          v-model.number="timeout"
          type="number"
          min="1"
          max="86400"
          required
      /></label>
      <label class="schedule-body"
        >{{ action === "agent" ? "指示" : "コマンド"
        }}<textarea v-model="body" rows="5" required />
      </label>
      <label><input v-model="enabled" type="checkbox" />有効</label>
      <div>
        <button
          type="submit"
          :disabled="
            !ready || busy(editId ?? 'new', editId ? 'update' : 'create')
          "
        >
          予約を保存</button
        ><button
          type="button"
          @click="
            editing = false;
            editGeneration++;
          "
        >
          キャンセル
        </button>
      </div>
    </form>
    <p v-if="scheduleDocument && !jobs.length">予約はありません。</p>
    <article
      v-for="job in jobs"
      :key="job.id"
      class="schedule-job"
      :data-schedule-id="job.id"
    >
      <h3>{{ job.draft.label }}</h3>
      <p>
        {{
          job.draft.action.kind === "agent"
            ? "エージェントへの指示"
            : "コマンド実行"
        }}
        ·
        {{
          job.draft.trigger.kind === "once"
            ? "一回"
            : `${job.draft.trigger.every_minutes}分ごと`
        }}
        · 次回 {{ when(job.next_ms) }} ·
        {{ job.draft.enabled ? "有効" : "無効" }}
      </p>
      <div>
        <button type="button" @click="begin(job)">編集</button
        ><button
          type="button"
          :disabled="!ready || busy(job.id, 'update')"
          @click="toggle(job)"
        >
          {{ job.draft.enabled ? "無効にする" : "有効にする" }}</button
        ><button
          type="button"
          :disabled="!ready || busy(job.id, 'run')"
          @click="run(job)"
        >
          今すぐ実行</button
        ><button
          type="button"
          @click="
            selected = job.id;
            runSelected = null;
          "
        >
          実行結果</button
        ><button type="button" @click="confirmDelete = job.id">削除</button>
      </div>
      <div v-if="confirmDelete === job.id" role="group" aria-label="削除の確認">
        <p>「{{ job.draft.label }}」を削除しますか？ 実行履歴は残ります。</p>
        <button
          type="button"
          :disabled="!ready || busy(job.id, 'remove')"
          @click="remove(job.id)"
        >
          削除を確定</button
        ><button type="button" @click="confirmDelete = null">キャンセル</button>
      </div>
    </article>
    <div class="schedule-actions">
      <h3>実行履歴</h3>
      <button
        v-if="selected || runSelected"
        type="button"
        @click="
          selected = null;
          runSelected = null;
        "
      >
        すべて表示
      </button>
    </div>
    <p v-if="scheduleDocument && !runs.length">
      {{
        runSelected
          ? "実行履歴の記録を待っています。"
          : "実行履歴はありません。"
      }}
    </p>
    <article
      v-for="run in runs"
      :key="run.id"
      class="schedule-job"
      :data-run-id="run.id"
    >
      <h4>{{ run.draft.label }}</h4>
      <p>
        {{ when(run.started_ms) }} ·
        {{
          run.state.phase === "running"
            ? "実行中"
            : (
                {
                  sent: "指示送信済み",
                  succeeded: "成功",
                  failed: "失敗",
                  interrupted: "中断",
                  unknown: "端末への送信結果不明",
                } as const
              )[run.state.kind]
        }}
      </p>
      <p>
        {{
          run.draft.action.kind === "agent"
            ? `対象ペイン ${run.draft.action.pane_id.slice(0, 8)}`
            : `実行先 ${run.draft.action.workspace_id.slice(0, 8)}`
        }}
      </p>
      <pre>{{
        run.draft.action.kind === "agent"
          ? run.draft.action.text
          : run.draft.action.command
      }}</pre>
      <template v-if="run.state.phase === 'finished'"
        ><p>
          終了 {{ when(run.state.at_ms)
          }}<span v-if="run.state.exit_code !== null">
            · 終了コード {{ run.state.exit_code }}</span
          >
        </p>
        <pre>{{ run.state.output }}</pre>
      </template>
    </article>
  </dialog>
</template>
<style scoped>
.schedule-manager {
  width: min(70rem, calc(100vw - 2rem));
  max-height: calc(100dvh - 2rem);
  overflow: auto;
}
.schedule-actions,
.schedule-job > div {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
  align-items: center;
}
.schedule-editor {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 15rem), 1fr));
  gap: 0.75rem;
  margin-block: 1rem;
}
.schedule-editor label {
  display: grid;
  gap: 0.25rem;
}
.schedule-body {
  grid-column: 1 / -1;
}
.schedule-job {
  border-top: 1px solid currentColor;
  padding-block: 0.75rem;
}
.schedule-job pre {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
</style>
