<script setup lang="ts">
import { computed, inject, onMounted, onBeforeUnmount, ref, watch } from "vue";
import type { ScheduledJob, ScheduleListResult, ScheduleDraft } from "@sodashitsu/protocol";
import { LOCAL_MACHINE_ID, type ConnectionPort } from "@sodashitsu/client-core";
import { ConnectionKey } from "../injection.js";
import { useSessionStore } from "../store/session.js";
import { useViewStore } from "../store/view.js";
import { useMachinesStore } from "../store/machines.js";
import { parseScheduleTime } from "../../../../../src/schedules";
type SchedulePort = ConnectionPort & {openSchedules(changed: () => void):Promise<void>;closeSchedules():void};
const conn = inject(ConnectionKey),
  session = useSessionStore(), view = useViewStore(), machines = useMachinesStore();
const port = conn as SchedulePort | undefined;
const data = ref<ScheduleListResult>({ jobs: [], runs: [] }),
  error = ref(""),
  busy = ref(false),
  editing = ref(false),
  selected = ref<string | null>(null);
const id = ref<string | undefined>(),
  label = ref(""),
  enabled = ref(true),
  actionType = ref<"agent" | "command">("agent"),
  target = ref(""),
  body = ref(""),
  trigger = ref<"once" | "interval">("once"),
  date = ref(""),
  every = ref(60),
  timeout = ref(600);
const isLocal = computed(() => machines.selectedId === LOCAL_MACHINE_ID);
const workspaces = computed(() => [...session.workspaces.values()]),
  panes = computed(() => [...session.panes.values()].filter((p) => p.agent && !p.virtual));
const targets = computed(() =>
  actionType.value === "agent"
    ? panes.value.map((p) => ({ id: p.id, name: p.label || p.agent?.label || p.id.slice(0, 8) }))
    : workspaces.value.map((w) => ({ id: w.id, name: w.label })),
);
const runs = computed(() =>
  data.value.runs.filter((r) => !selected.value || r.jobId === selected.value),
);
const statuses = {
  running: "実行中",
  sent: "指示送信済み",
  unknown: "結果不明",
  succeeded: "成功",
  failed: "失敗",
  interrupted: "中断",
};
let timer: ReturnType<typeof setInterval> | undefined, dead = false, generation = 0, opened = false;
const visible = ref(typeof document === 'undefined' || document.visibilityState === 'visible');
let originalDate: number | undefined;
function message(error: unknown): string {
  return error && typeof error === 'object' && 'code' in error && error.code === 'outcome_unknown'
    ? '結果を確認できません。一覧と履歴を確認してください。' : error instanceof Error ? error.message : '予約を操作できません';
}
async function refresh() {
  if (!opened) return;
  const current = generation;
  try {
    const result = await conn?.request("schedule.list", {});
    if (!dead && opened && generation === current && result) {
      data.value = result;
      error.value = "";
    }
  } catch {
    if (!dead && opened && generation === current) error.value = "予約を取得できません";
  }
}
function localDate(value: string) {
  const d = new Date(value);
  return new Date(d.getTime() - d.getTimezoneOffset() * 60000).toISOString().slice(0, 16);
}
function edit(job?: ScheduledJob) {
  if (busy.value || !isLocal.value) return;
  if(job?.action.type==="reminder"){error.value="リマインダーはデスクトップアシスタントで削除・再登録してください。";return;}
  id.value = job?.id;
  label.value = job?.label ?? "";
  enabled.value = job?.enabled ?? true;
  actionType.value = job?.action.type ?? (panes.value.length ? "agent" : "command");
  target.value = job
    ? job.action.type === "agent"
      ? job.action.paneId
      : job.action.workspaceId
    : (targets.value[0]?.id ?? "");
  body.value = job ? (job.action.type === "agent" ? job.action.text : job.action.command) : "";
  trigger.value = job?.trigger.type ?? "once";
  date.value = localDate(
    job
      ? job.trigger.type === "once"
        ? job.trigger.at
        : job.trigger.startAt
      : new Date(Date.now() + 300000).toISOString(),
  );
  originalDate = job ? Date.parse(job.trigger.type === 'once' ? job.trigger.at : job.trigger.startAt) : undefined;
  every.value = job?.trigger.type === "interval" ? job.trigger.everyMinutes : 60;
  timeout.value = job?.timeoutSeconds ?? 600;
  editing.value = true;
}
async function save() {
  if (busy.value || !opened) return;
  const current = generation;
  busy.value = true;
  try {
    const at = new Date(parseScheduleTime(date.value, originalDate)).toISOString();
    const job: ScheduleDraft = {
      label: label.value,
      enabled: enabled.value,
      timeoutSeconds: timeout.value,
      trigger:
        trigger.value === "once"
          ? { type: "once", at }
          : { type: "interval", startAt: at, everyMinutes: every.value },
      action:
        actionType.value === "agent"
          ? { type: "agent", paneId: target.value, text: body.value }
          : { type: "command", workspaceId: target.value, command: body.value },
    };
    await conn?.request("schedule.save", { ...(id.value ? { id: id.value } : {}), job });
    if (current !== generation) return;
    editing.value = false;
    await refresh();
  } catch (e) {
    if (current === generation) error.value = message(e);
  } finally {
    if (current === generation) busy.value = false;
  }
}
async function toggle(job: ScheduledJob) {
  if (!opened) return; const current = generation;
  try {
    await conn?.request("schedule.save", { id: job.id, job: { ...job, enabled: !job.enabled } });
    await refresh();
  } catch (e) {
    if (current === generation) error.value = message(e);
  }
}
async function run(job: ScheduledJob) {
  if (!opened) return; const current = generation;
  try {
    await conn?.request("schedule.run", { id: job.id });
    if (current !== generation) return;
    selected.value = job.id;
    await refresh();
  } catch (e) {
    if (current === generation) error.value = message(e);
  }
}
async function remove(job: ScheduledJob) {
  if (!opened) return; const current = generation;
  if (!window.confirm(`予約「${job.label}」を削除しますか？ 実行履歴は残ります。`)) return;
  try {
    await conn?.request("schedule.remove", { id: job.id });
    if (current !== generation) return;
    if (selected.value === job.id) selected.value = null;
    await refresh();
  } catch (e) {
    if (current === generation) error.value = message(e);
  }
}
function when(value: string | null) {
  return value ? new Date(value).toLocaleString() : "—";
}
function retire() { generation++; opened=false; busy.value=false; editing.value=false; error.value=""; if (timer) clearInterval(timer); timer=undefined; port?.closeSchedules(); data.value={jobs:[],runs:[]}; }
function sync() {
  retire();
  if (dead || !visible.value || view.screen !== 'schedule' || view.connectionState !== 'open' || machines.selectedId !== LOCAL_MACHINE_ID || !port) return;
  const current=generation;
  void port.openSchedules(() => { if (opened && current === generation) void refresh(); }).then(() => {
    if (dead || current !== generation) return;
    opened=true; void refresh(); timer=setInterval(() => { if (opened && current === generation) void refresh(); },5000);
  }).catch(() => { if (!dead && current === generation) error.value='予約を取得できません'; });
}
const visibility = () => { visible.value=document.visibilityState === 'visible'; };
watch(() => [view.screen,view.connectionState,machines.selectedId,visible.value],sync);
onMounted(() => { document.addEventListener('visibilitychange',visibility); sync(); });
onBeforeUnmount(() => {
  dead = true; document.removeEventListener('visibilitychange',visibility); retire();
});
</script>
<template>
  <section class="schedule-view" aria-label="処理の予約">
    <header>
      <h1>予約</h1>
      <button data-assistant-action :disabled="!isLocal" @click="edit()">予約を登録</button><button data-assistant-action :disabled="!isLocal" @click="refresh">更新</button>
    </header>
    <p v-if="!isLocal" data-schedule-local-only role="status">予約は操作元のローカル機器でのみ管理できます。</p>
    <template v-else>
    <p v-if="error" role="alert">{{ error }}</p>
    <form v-if="editing" @submit.prevent="save" class="schedule-editor">
      <label>名前<input v-model="label" required maxlength="100" /></label>
      <label
        >実行内容<select v-model="actionType" @change="target = targets[0]?.id ?? ''">
          <option value="agent">エージェントへの指示</option>
          <option value="command">コマンド実行</option>
        </select></label
      >
      <label
        >{{ actionType === "agent" ? "対象ペイン" : "実行先ワークスペース"
        }}<select v-model="target" required>
          <option v-for="t in targets" :key="t.id" :value="t.id">{{ t.name }}</option>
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
        }}<input type="datetime-local" v-model="date" required
      /></label>
      <label v-if="trigger === 'interval'"
        >間隔（分）<input type="number" min="1" max="525600" v-model.number="every" required
      /></label>
      <label
        >実行の上限（秒）<input type="number" min="1" max="86400" v-model.number="timeout" required
      /></label>
      <label class="schedule-body"
        >{{ actionType === "agent" ? "指示" : "コマンド"
        }}<textarea v-model="body" required maxlength="16384" rows="5" />
      </label>
      <label><input type="checkbox" v-model="enabled" />有効</label>
      <div>
        <button data-assistant-action :disabled="busy" type="submit">予約を保存</button
        ><button data-assistant-action type="button" :disabled="busy" @click="editing = false">キャンセル</button>
      </div>
    </form>
    <p v-if="!data.jobs.length">予約はありません。</p>
    <div class="schedule-jobs">
      <article
        v-for="job in data.jobs"
        :key="job.id"
        class="schedule-job"
        :data-schedule-id="job.id"
      >
        <h2>{{ job.label }}</h2>
        <p>
          {{ job.action.type === "agent" ? "エージェントへの指示" : job.action.type === "reminder" ? "リマインダー" : "コマンド実行" }} ·
          {{ job.trigger.type === "once" ? "一回" : `${job.trigger.everyMinutes}分ごと` }} · 次回
          {{ when(job.nextRunAt) }}
        </p>
        <div>
          <button data-assistant-action @click="edit(job)">編集</button
          ><button data-assistant-action @click="toggle(job)">{{ job.enabled ? "無効にする" : "有効にする" }}</button
          ><button data-assistant-action @click="run(job)">今すぐ実行</button
          ><button @click="selected = job.id">実行結果</button
          ><button data-assistant-action @click="remove(job)">削除</button>
        </div>
      </article>
    </div>
    <header>
      <h2>実行履歴</h2>
      <button v-if="selected" @click="selected = null">すべて表示</button>
    </header>
    <p v-if="!runs.length">実行履歴はありません。</p>
    <details v-for="run in runs" :key="run.id" :data-run-id="run.id">
      <summary>{{ run.label }} · {{ statuses[run.status] }} · {{ when(run.startedAt) }}</summary>
      <p>終了 {{ when(run.finishedAt) }} · 終了コード {{ run.exitCode ?? "—" }}</p>
      <pre>{{ run.input }}</pre>
      <pre>{{ run.output || "出力なし" }}</pre>
    </details>
    </template>
  </section>
</template>
<style scoped>
.schedule-view {
  height: 100%;
  overflow: auto;
  padding: 12px;
  box-sizing: border-box;
  color: var(--soda-fg);
  background: var(--soda-bg);
}
header,
.schedule-job > div {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
}
h1,
h2 {
  margin: 8px 0;
  font-size: 1.1em;
}
button,
input,
select,
textarea {
  font: inherit;
  color: var(--soda-fg);
  background: var(--soda-menu-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 4px;
  box-sizing: border-box;
}
button {
  padding: 5px 9px;
  cursor: pointer;
}
button:hover {
  background: var(--soda-menu-hover-bg);
}
.schedule-editor {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px;
  border: 1px solid var(--soda-menu-border);
  padding: 12px;
}
label {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
input,
select,
textarea {
  padding: 6px;
  min-width: 0;
  width: 100%;
}
input[type="checkbox"] {
  width: auto;
  align-self: flex-start;
}
.schedule-body {
  grid-column: 1/-1;
}
.schedule-job,
details {
  border: 1px solid var(--soda-menu-border);
  padding: 10px;
  margin-top: 8px;
}
pre {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
summary {
  cursor: pointer;
}
@media (max-width: 600px) {
  .schedule-editor {
    grid-template-columns: 1fr;
  }
  .schedule-view {
    padding: 8px;
  }
}
</style>
