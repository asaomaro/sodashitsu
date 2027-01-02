<script setup lang="ts">
import { computed, inject, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  usageOverviewAssessment,
  USAGE_OVERVIEW_ASSESSMENT_RULE,
  USAGE_OVERVIEW_ASSESSMENT_LIMIT,
} from "@sodashitsu/client-core";
import type { UsageInsights, UsageInsightsParams, InsightGroup } from "@sodashitsu/protocol";
import { ConnectionKey, UsageInsightsPortKey, NativeCompositionKey } from "../injection.js";
import { useViewStore } from "../store/view.js";
import { useMachinesStore } from "../store/machines.js";
import { useUsageStore } from "../store/usage.js";
import { kindLabel } from "./dashboardModel.js";
import {
  bucketPath,
  bucketSeries,
  dateSlots,
  delta,
  exportInsights,
  limitForecast,
  limitWindows,
  rate,
  tokenBreakdown,
  totalLabel,
  type BucketGranularity,
  type LimitPoint,
} from "./insightsModel.js";

const props = withDefaults(defineProps<{ layout?: string; active?: boolean }>(), {
  layout: "overview",
  active: true,
});
const layout = computed(() => props.layout);
const emit = defineEmits<{
  loaded: [range: { from: string; to: string }];
  insights: [params: UsageInsightsParams | null];
}>();

const conn = inject(ConnectionKey, null),
  port = inject(UsageInsightsPortKey, null),
  machines = useMachinesStore(),
  usage = useUsageStore(),
  view = useViewStore();
const native = inject(NativeCompositionKey, null);
const pageVisible = ref(!document.hidden);
const visibilityChanged = () => {
  pageVisible.value = !document.hidden;
};

const today = () => new Date().toISOString().slice(0, 10);
const to = ref(today()),
  from = ref(new Date(Date.now() - 29 * 86400000).toISOString().slice(0, 10));
const activePreset = ref<number | null>(30);
const kind = ref(""),
  model = ref(""),
  project = ref(""),
  account = ref(""),
  role = ref(""),
  zone = ref(Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC"),
  machine = ref("current"),
  bucket = ref<BucketGranularity>("day"),
  chartMode = ref<"trend" | "roles">("trend");
const sessionFilter = ref(""),
  sessionFilterLabel = ref(""),
  detailMachine = ref("");
const result = ref<UsageInsights | null>(null),
  peers = ref<{ id: string; label: string; data: UsageInsights | null; error: string }[]>([]),
  busy = ref(false),
  error = ref(""),
  selectedSession = ref(""),
  filtersOpen = ref(false);
const sessionView = ref<"list" | "tree">("list"),
  sessionSort = ref<"tokens" | "errors" | "tools" | "recent">("tokens"),
  onlyFailedSessions = ref(false),
  onlyFailedTools = ref(false);

let lastReportSelection: UsageInsightsParams | null = null,
  lastReportMachine: string | null = null,
  lastReportConnection: (() => boolean) | null = null;
let disposed = false,
  epoch = 0,
  lastKey = "",
  timer: ReturnType<typeof setTimeout> | undefined,
  reloadTimer: ReturnType<typeof setTimeout> | undefined;
let activeRead: Promise<unknown> | null = null,
  cancelTimeout: (() => void) | null = null;

const pending = () => {
  if (timer) clearTimeout(timer);
  timer = undefined;
  if (reloadTimer) clearTimeout(reloadTimer);
  reloadTimer = undefined;
  const cancel = cancelTimeout;
  cancelTimeout = null;
  cancel?.();
};

onBeforeUnmount(() => {
  disposed = true;
  epoch++;
  pending();
  document.removeEventListener("visibilitychange", visibilityChanged);
});

watch(
  () => machines.selectedId,
  () => {
    epoch++;
    pending();
    lastReportSelection = null;
    lastReportMachine = null;
    lastReportConnection = null;
    emit("insights", null);
    sessionFilter.value = "";
    sessionFilterLabel.value = "";
    selectedSession.value = "";
    project.value = "";
    account.value = "";
    model.value = "";
    machine.value = "current";
    result.value = null;
    peers.value = [];
    history.clear();
    notified.clear();
    alerts.value = [];
    limits.value = [];
    busy.value = false;
    void load();
  },
);

async function fetchAt(id: string, params: UsageInsightsParams, current: () => boolean) {
  while (activeRead) {
    try {
      await activeRead;
    } catch {}
    if (!current()) throw new Error("stale");
  }
  if (!current()) throw new Error("stale");
  const request = port ? port(id, params, current) : conn!.request("agent.usage_insights", params);
  activeRead = request;
  void request
    .finally(() => {
      if (activeRead === request) activeRead = null;
    })
    .catch(() => {});
  let timeout: ReturnType<typeof setTimeout> | undefined,
    cancel: (() => void) | null = null;
  const deadline = new Promise<never>((_, reject) => {
    timeout = setTimeout(() => reject(new Error("timeout")), 15000);
    cancel = () => {
      clearTimeout(timeout);
      reject(new Error("stale"));
    };
    cancelTimeout = cancel;
  });
  try {
    return await Promise.race([request, deadline]);
  } finally {
    clearTimeout(timeout);
    if (cancelTimeout === cancel) cancelTimeout = null;
  }
}

async function load(refresh = false) {
  if (
    !conn ||
    busy.value ||
    !props.active ||
    !pageVisible.value ||
    view.screen !== "dashboard" ||
    view.connectionState !== "open"
  )
    return;
  emit("insights", null);
  pending();
  const version = ++epoch;
  busy.value = true;
  error.value = "";
  const connection = view.connectionState,
    ownerScreen = view.screen,
    ownerMachine = machines.selectedId;
  const current = () =>
    !disposed &&
    version === epoch &&
    props.active &&
    pageVisible.value &&
    view.screen === "dashboard" &&
    view.screen === ownerScreen &&
    view.connectionState === connection &&
    connection === "open" &&
    machines.selectedId === ownerMachine;
  const params: UsageInsightsParams = {
    from: from.value,
    to: to.value,
    timezone: zone.value,
    ...(sessionFilter.value ? { session: sessionFilter.value } : {}),
    ...(kind.value ? { kind: kind.value as "claude" | "codex" | "muse" | "agy" | "copilot" } : {}),
    ...(model.value ? { model: model.value } : {}),
    ...(project.value ? { project: project.value } : {}),
    ...(account.value ? { account: account.value } : {}),
    ...(role.value ? { role: role.value as "main" | "sub" | "unknown" } : {}),
  };
  const key = JSON.stringify([machines.selectedId, machine.value, params]);
  if (!refresh || key !== lastKey) {
    peers.value = [];
    if (!refresh) detailMachine.value = "";
  }
  lastKey = key;
  try {
    if (machine.value === "all") {
      const targets = machines.sections.filter(
        (s) => s.id === machines.selectedId || machines.isSelectable(s.id),
      );
      const values = await Promise.all(
        targets.map(async (s) => {
          try {
            return { id: s.id, label: s.label, data: await fetchAt(s.id, params, current), error: "" };
          } catch {
            return {
              id: s.id,
              label: s.label,
              data: null,
              error: "取得できません（未接続・未対応・タイムアウト）",
            };
          }
        }),
      );
      if (!current()) return;
      peers.value = values;
      const chosen =
        values.find((v) => v.id === machines.selectedId && v.data) ?? values.find((v) => v.data);
      result.value = chosen?.data ?? null;
      detailMachine.value = chosen?.label ?? "";
      if (!result.value) throw new Error("all machines unavailable");
    } else {
      const targetId = machine.value === "current" ? machines.selectedId : machine.value;
      const value = await fetchAt(targetId, params, current);
      if (!current()) return;
      result.value = value;
      peers.value = [];
      detailMachine.value = machines.sections.find((s) => s.id === targetId)?.label ?? "ローカルPC";
    }
    emit("loaded", { from: params.from, to: params.to });
    lastReportSelection =
      machine.value === "current" || machine.value === machines.selectedId ? params : null;
    lastReportMachine = lastReportSelection ? machines.selectedId : null;
    lastReportConnection =
      lastReportSelection && native ? native.client.localManagementConnection() : null;
    emit("insights", lastReportSelection);
    if (result.value?.collecting || peers.value.some((p) => p.data?.collecting))
      timer = setTimeout(() => void load(true), 3000);
  } catch {
    if (!disposed && version === epoch) {
      result.value = null;
      peers.value = [];
      error.value =
        "拡張分析を取得できませんでした。接続先の対応版、日付、タイムゾーンを確認してください。";
    }
  } finally {
    if (!disposed && version === epoch) busy.value = false;
  }
}

watch(
  [() => props.active, pageVisible, () => view.screen, () => view.connectionState],
  (next, previous) => {
    const reportTab =
      previous[0] &&
      !next[0] &&
      previous[1] &&
      next[1] &&
      previous[2] === "dashboard" &&
      next[2] === "dashboard" &&
      previous[3] === "open" &&
      next[3] === "open" &&
      lastReportMachine === machines.selectedId &&
      (lastReportConnection?.() ?? !native);
    const selected = reportTab && result.value ? lastReportSelection : null;
    pending();
    epoch++;
    busy.value = false;
    emit("insights", selected);
    if (props.active && pageVisible.value && view.screen === "dashboard" && view.connectionState === "open")
      void load(true);
    else if (!reportTab) {
      lastReportSelection = null;
      lastReportMachine = null;
      lastReportConnection = null;
      result.value = null;
      peers.value = [];
    }
  },
  { flush: "sync" },
);

function scheduleReload() {
  pending();
  epoch++;
  busy.value = false;
  lastReportSelection = null;
  lastReportMachine = null;
  lastReportConnection = null;
  emit("insights", null);
  reloadTimer = setTimeout(() => void load(), 120);
}

watch([from, to], () => {
  const days = Math.round((Date.parse(to.value) - Date.parse(from.value)) / 86400000) + 1;
  activePreset.value = to.value === today() && [7, 30, 90].includes(days) ? days : null;
  scheduleReload();
});
watch([zone, kind, model, project, account, role, machine, sessionFilter], () => {
  scheduleReload();
});

onMounted(() => {
  document.addEventListener("visibilitychange", visibilityChanged);
  void load();
});

function preset(days: number) {
  activePreset.value = days;
  to.value = today();
  from.value = new Date(Date.now() - (days - 1) * 86400000).toISOString().slice(0, 10);
}

function clearAllFilters() {
  kind.value = "";
  model.value = "";
  project.value = "";
  account.value = "";
  role.value = "";
  sessionFilter.value = "";
  sessionFilterLabel.value = "";
}

const activeFilterChips = computed(() => {
  const chips: { id: string; label: string; clear: () => void }[] = [];
  if (kind.value)
    chips.push({ id: "kind", label: `種類: ${kindLabel(kind.value)}`, clear: () => (kind.value = "") });
  if (model.value)
    chips.push({ id: "model", label: `モデル: ${model.value}`, clear: () => (model.value = "") });
  if (project.value) {
    const lbl = result.value?.options.projects.find((p) => p.key === project.value)?.label ?? project.value;
    chips.push({ id: "project", label: `PJ: ${lbl}`, clear: () => (project.value = "") });
  }
  if (account.value) {
    const lbl = result.value?.options.accounts.find((a) => a.key === account.value)?.label ?? account.value;
    chips.push({ id: "account", label: `設定: ${lbl}`, clear: () => (account.value = "") });
  }
  if (role.value)
    chips.push({ id: "role", label: `役割: ${roleName(role.value)}`, clear: () => (role.value = "") });
  if (sessionFilter.value)
    chips.push({
      id: "session",
      label: `セッション: ${sessionFilterLabel.value || sessionFilter.value.slice(0, 8)}`,
      clear: () => {
        sessionFilter.value = "";
        sessionFilterLabel.value = "";
      },
    });
  return chips;
});

const tokenLabel = (g: Pick<InsightGroup, "calls" | "total">) =>
  g.calls > 0 ? totalLabel(g.total) : "未取得";
const assessment = computed(() => (result.value ? usageOverviewAssessment(result.value) : null));
const change = computed(() =>
  result.value && result.value.totals.calls && result.value.previous.calls
    ? delta(result.value.totals.total, result.value.previous.total)
    : null,
);
const subRatio = computed(() => {
  const r = result.value;
  if (!r) return null;
  const main = r.byRole.find((x) => x.key === "main")?.total ?? 0,
    sub = r.byRole.find((x) => x.key === "sub")?.total ?? 0;
  return rate(sub, main + sub);
});
const cacheRatio = computed(() => {
  const t = result.value?.totals;
  return t ? rate(t.cacheRead, t.input + t.cacheRead) : null;
});
const totalBreakdown = computed(() =>
  result.value ? tokenBreakdown(result.value.totals) : { inputPct: 0, outputPct: 0, cacheReadPct: 0, cacheWritePct: 0, hasData: false },
);
const totalActivityCount = computed(() => {
  const a = result.value?.activity;
  return a ? a.started + a.completed + a.aborted + a.failed : 0;
});

const categories = computed(() => {
  const map = new Map<string, number>();
  for (const t of (result.value?.tools ?? []).filter((t) => !t.nested))
    map.set(t.category, (map.get(t.category) ?? 0) + t.calls);
  return [...map].sort((a, b) => b[1] - a[1]);
});
const filteredTools = computed(() => {
  const list = result.value?.tools ?? [];
  return onlyFailedTools.value ? list.filter((t) => t.failed > 0) : list;
});
const categoryName = (s: string) =>
  ({ shell: "シェル", file: "ファイル", search: "検索", mcp: "MCP", skill: "Skill", agent: "エージェント", other: "その他" })[s] ?? s;
const roleName = (s: string) =>
  ({ main: "メイン", sub: "サブエージェント", unknown: "区分未取得" })[s] ?? s;

const selected = computed(() => result.value?.sessions.find((s) => s.key === selectedSession.value));
const selectedBreakdown = computed(() => (selected.value ? tokenBreakdown(selected.value) : null));

const limits = ref<
    { key: string; account: string; label: string; usedPct: number; resetsAt?: number; forecast: number | null }[]
  >([]),
  history = new Map<string, LimitPoint[]>(),
  notified = new Set<string>(),
  alerts = ref<string[]>([]),
  alertsOn = ref(false);

watch(
  () => usage.accounts,
  (accounts) => {
    const now = Date.now();
    limits.value = limitWindows(accounts).map((w) => {
      w.key = `${machines.selectedId}:${w.key}`;
      const old = history.get(w.key) ?? [],
        last = old.at(-1);
      const points = last && (last.used > w.usedPct || last.reset !== w.resetsAt) ? [] : old;
      if (!last || last.at < now - 10000)
        points.push({ at: now, used: w.usedPct, ...(w.resetsAt !== undefined ? { reset: w.resetsAt } : {}) });
      history.set(w.key, points.slice(-120));
      const expired = w.stale === true || (w.resetsAt !== undefined && w.resetsAt <= now);
      const forecast = expired ? null : limitForecast(points, now),
        key = w.key + ":" + w.resetsAt;
      if (
        alertsOn.value &&
        !expired &&
        !notified.has(key) &&
        (w.usedPct >= 90 || (forecast !== null && forecast - now < 3600000 && (!w.resetsAt || forecast < w.resetsAt)))
      ) {
        notified.add(key);
        alerts.value.push(`${w.account} ${w.label}：上限が近づいています`);
      }
      return { ...w, forecast };
    });
  },
  { immediate: true },
);

function download(format: "json" | "csv") {
  if (!result.value) return;
  const url = URL.createObjectURL(
    new Blob([exportInsights(result.value, format)], {
      type: format === "json" ? "application/json" : "text/csv;charset=utf-8",
    }),
  );
  const a = document.createElement("a");
  a.href = url;
  a.download = `soda-usage-${result.value.from}-${result.value.to}.${format}`;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

// Bucket-aware trend & role series (fixes SVG ignoring day/week/month!)
const currentAxis = computed(() =>
  result.value ? dateSlots(result.value.from, result.value.to, result.value.timezone) : [],
);
const previousAxis = computed(() => {
  const r = result.value;
  if (!r) return [];
  const start = Date.parse(r.from + "T00:00:00Z"),
    end = Date.parse(r.to + "T00:00:00Z"),
    length = end - start + 86400000;
  return dateSlots(
    new Date(start - length).toISOString().slice(0, 10),
    new Date(start - 86400000).toISOString().slice(0, 10),
    r.timezone,
  );
});

const currentBuckets = computed(() =>
  bucketSeries(result.value?.byDay ?? [], currentAxis.value, bucket.value),
);
const previousBuckets = computed(() =>
  bucketSeries(result.value?.previousByDay ?? [], previousAxis.value, bucket.value),
);
const maxBucket = computed(() =>
  Math.max(
    1,
    ...currentBuckets.value.map((p) => p.total ?? 0),
    ...previousBuckets.value.map((p) => p.total ?? 0),
  ),
);
const currentLinePath = computed(() => bucketPath(currentBuckets.value, maxBucket.value, 640, 180));
const previousLinePath = computed(() => bucketPath(previousBuckets.value, maxBucket.value, 640, 180));

const roleBuckets = computed(() => {
  const byDayRole = result.value?.byDayRole ?? [];
  const make = (r: string) => {
    const rows = byDayRole
      .filter((x) => x.key.endsWith(":" + r))
      .map((x) => ({ ...x, key: x.key.slice(0, 10) }));
    return new Map(bucketSeries(rows, currentAxis.value, bucket.value).map((p) => [p.key, p.total ?? 0]));
  };
  const mainMap = make("main"),
    subMap = make("sub"),
    unkMap = make("unknown");
  return currentBuckets.value.map((p) => ({
    key: p.key,
    total: p.total,
    main: mainMap.get(p.key) ?? 0,
    sub: subMap.get(p.key) ?? 0,
    unknown: unkMap.get(p.key) ?? 0,
  }));
});
const maxRoleBucket = computed(() =>
  Math.max(1, ...roleBuckets.value.map((p) => p.total ?? 0)),
);

const hourlySeries = computed(() => {
  const rows = Array.from({ length: 24 }, (_, hour) => {
    const found = result.value?.byHour.find((r) => Number(r.key) === hour);
    return { hour, known: (found?.calls ?? 0) > 0, total: found?.total ?? 0, calls: found?.calls ?? 0 };
  });
  const max = Math.max(1, ...rows.map((r) => r.total));
  const peak = rows.reduce((best, cur) => (cur.total > best.total ? cur : best), rows[0]!);
  return { rows, max, peak: peak.total > 0 ? peak : null };
});

const parentGroups = computed(() => {
  const rows = result.value?.sessions ?? [];
  const parents = rows.filter((s) => !s.parent || !rows.some((p) => p.key === s.parent));
  return parents
    .slice(0, 16)
    .map((parent) => ({ parent, children: rows.filter((s) => s.parent === parent.key).slice(0, 16) }));
});

const sortedSessions = computed(() => {
  let rows = [...(result.value?.sessions ?? [])];
  if (onlyFailedSessions.value) rows = rows.filter((s) => s.errors > 0);
  if (sessionSort.value === "errors") rows.sort((a, b) => b.errors - a.errors || b.total - a.total);
  else if (sessionSort.value === "tools") rows.sort((a, b) => b.tools - a.tools || b.total - a.total);
  else if (sessionSort.value === "recent") rows.sort((a, b) => b.lastAt - a.lastAt);
  else rows.sort((a, b) => b.total - a.total);
  return rows.slice(0, 48);
});

const maxModelTotal = computed(() => Math.max(1, ...(result.value?.byModel ?? []).map((m) => m.total)));
const maxKindTotal = computed(() => Math.max(1, ...(result.value?.byKind ?? []).map((k) => k.total)));
const maxAccountTotal = computed(() => Math.max(1, ...(result.value?.byAccount ?? []).map((a) => a.total)));
const multiPcAvailable = computed(() => machines.sections.length > 1);
</script>

<template>
  <section class="insights" data-usage-insights aria-label="利用分析ダッシュボード">
    <!-- Compact Unified Filter & Status Toolbar -->
    <div class="toolbar-card">
      <div class="filter-toolbar">
        <div class="preset-group" role="group" aria-label="集計期間">
          <button
            v-for="d in [7, 30, 90]"
            :key="d"
            :aria-pressed="activePreset === d"
            :disabled="busy"
            @click="preset(d)"
          >
            {{ d }}日
          </button>
        </div>
        <span class="range-pill">
          {{ result?.from ?? from }} 〜 {{ result?.to ?? to }}
          <small>{{ result?.timezone ?? zone }}</small>
        </span>
        <div class="toolbar-actions">
          <button
            data-assistant-feature
            :aria-expanded="filtersOpen"
            :class="{ active: filtersOpen || activeFilterChips.length > 0 }"
            @click="filtersOpen = !filtersOpen"
          >
            絞り込み{{ activeFilterChips.length ? ` (${activeFilterChips.length})` : "" }}
          </button>
          <button :disabled="busy" @click="load(true)">{{ busy ? "集計中…" : "更新" }}</button>
          <button v-if="result" data-assistant-action @click="download('csv')">CSV</button>
          <button v-if="result" data-assistant-action @click="download('json')">JSON</button>
        </div>
      </div>

      <div v-if="activeFilterChips.length" class="filter-chips">
        <button v-for="chip in activeFilterChips" :key="chip.id" class="chip" @click="chip.clear()">
          {{ chip.label }} <span aria-hidden="true">×</span>
        </button>
        <button class="chip-clear" @click="clearAllFilters">すべて解除</button>
      </div>

      <form v-show="filtersOpen" class="insights-filters" @submit.prevent="load()">
        <label>開始<input v-model="from" type="date" :disabled="busy" /></label>
        <label>終了<input v-model="to" type="date" :disabled="busy" /></label>
        <label v-if="multiPcAvailable">
          PC
          <select v-model="machine" :disabled="busy">
            <option value="current">現在のPC</option>
            <option v-if="port" value="all">接続中の全PCを比較</option>
            <option v-for="s in machines.sections" :key="s.id" :value="s.id">{{ s.label }}</option>
          </select>
        </label>
        <label>
          種類
          <select v-model="kind" :disabled="busy">
            <option value="">すべて</option>
            <option value="claude">Claude Code</option>
            <option value="codex">Codex</option>
            <option value="muse">Muse Code</option>
            <option value="agy">Antigravity CLI</option>
            <option value="copilot">GitHub Copilot CLI</option>
          </select>
        </label>
        <label>
          モデル
          <select v-model="model" :disabled="busy">
            <option value="">すべて</option>
            <option v-for="s in result?.options.models" :key="s" :value="s">{{ s }}</option>
          </select>
        </label>
        <label>
          プロジェクト／WS
          <select v-model="project" :disabled="busy">
            <option value="">すべて</option>
            <option v-for="s in result?.options.projects" :key="s.key" :value="s.key">{{ s.label }}</option>
          </select>
        </label>
        <label>
          設定単位
          <select v-model="account" :disabled="busy">
            <option value="">すべて</option>
            <option v-for="s in result?.options.accounts" :key="s.key" :value="s.key">{{ s.label }}</option>
          </select>
        </label>
        <label>
          役割
          <select v-model="role" :disabled="busy">
            <option value="">すべて</option>
            <option value="main">メイン</option>
            <option value="sub">サブ</option>
            <option value="unknown">未取得</option>
          </select>
        </label>
        <label>
          時刻基準
          <select v-model="zone" :disabled="busy">
            <option :value="Intl.DateTimeFormat().resolvedOptions().timeZone">PCローカル時刻</option>
            <option value="UTC">UTC</option>
          </select>
        </label>
      </form>

      <div v-if="result" class="collection-state" role="status">
        <span class="status-dot" :class="{ warning: result.partial, collecting: result.collecting }">
          {{ result.collecting ? "● 続きを集計中" : result.partial ? "● 一部の記録" : "● 読取済み" }}
        </span>
        <span>対象 {{ detailMachine || "ローカルPC" }} · {{ new Date(result.asOf).toLocaleTimeString() }} 更新</span>
      </div>
    </div>

    <p v-if="error" class="error-banner" role="alert">{{ error }}</p>
    <p v-if="busy && !result && !error" class="loading-banner" role="status">記録を読み取っています…</p>

    <!-- Slot for Compare Tab Hero (Account Cost at top!) -->
    <slot name="compare-top" />

    <template v-if="result">
      <p v-if="result.coverage.every((c) => c.files === 0)" class="empty-banner">
        対象のログを検出できませんでした。未取得を利用ゼロとは扱いません。
      </p>

      <!-- =========================================================
           TAB 1: OVERVIEW (概要)
           ========================================================= -->
      <template v-if="layout === 'overview'">
        <!-- Live Quota Strip (visually separated from historical analytics) -->
        <section
          v-if="limits.length && (machine === 'current' || machine === 'all' || machine === machines.selectedId)"
          class="live-quota-strip"
          aria-label="現在の利用制限枠"
        >
          <div class="strip-head">
            <div class="strip-title">
              <span class="live-badge">LIVE 制限枠</span>
              <small>現在接続PCのリアルタイム使用率（期間フィルター非連動）</small>
            </div>
            <label class="alert-toggle">
              <input v-model="alertsOn" type="checkbox" /> 上限接近を通知
            </label>
          </div>
          <p v-for="alert in alerts" :key="alert" class="quota-alert" role="alert">{{ alert }}</p>
          <div class="quota-grid">
            <article v-for="l in limits" :key="l.key" class="quota-item">
              <div class="quota-row">
                <span>{{ l.account }} / {{ l.label }}</span>
                <strong :class="{ warn: l.usedPct >= 80 }">{{ l.usedPct }}%</strong>
              </div>
              <div class="bar-track">
                <i :class="{ warn: l.usedPct >= 80 }" :style="{ width: Math.min(100, l.usedPct) + '%' }" />
              </div>
              <small>
                {{
                  l.forecast
                    ? `推定到達 ${new Date(l.forecast).toLocaleTimeString()}`
                    : l.resetsAt
                      ? `リセット ${new Date(l.resetsAt).toLocaleTimeString()}`
                      : "推定観測を収集中"
                }}
              </small>
            </article>
          </div>
        </section>

        <!-- 4 Redesigned KPI Cards -->
        <div class="insights-metrics">
          <article class="kpi-card">
            <div class="kpi-top">
              <span>期間の取得トークン</span>
              <span
                v-if="change !== null"
                class="delta-badge"
                :class="{ up: change > 0, down: change < 0 }"
              >
                {{ change >= 0 ? "+" : "" }}{{ change.toFixed(1) }}%
              </span>
            </div>
            <strong>{{ tokenLabel(result.totals) }}</strong>
            <div v-if="totalBreakdown.hasData" class="token-split-bar" aria-label="トークン内訳比率">
              <i class="seg-in" :style="{ width: totalBreakdown.inputPct + '%' }" :title="`入力 ${result.totals.input.toLocaleString()}`" />
              <i class="seg-out" :style="{ width: totalBreakdown.outputPct + '%' }" :title="`出力 ${result.totals.output.toLocaleString()}`" />
              <i class="seg-cr" :style="{ width: totalBreakdown.cacheReadPct + '%' }" :title="`キャッシュ読取 ${result.totals.cacheRead.toLocaleString()}`" />
              <i class="seg-cw" :style="{ width: totalBreakdown.cacheWritePct + '%' }" :title="`キャッシュ書込 ${result.totals.cacheWrite.toLocaleString()}`" />
            </div>
            <div class="token-legend">
              <span><b class="dot seg-in" />入力 {{ totalLabel(result.totals.input) }}</span>
              <span><b class="dot seg-out" />出力 {{ totalLabel(result.totals.output) }}</span>
              <span><b class="dot seg-cr" />読取 {{ totalLabel(result.totals.cacheRead) }}</span>
            </div>
          </article>

          <article class="kpi-card">
            <div class="kpi-top">
              <span>セッション・処理ターン</span>
              <small>{{ result.totals.calls.toLocaleString() }} 応答</small>
            </div>
            <strong>{{ result.sessions.length.toLocaleString() }} <small class="unit">件</small></strong>
            <small v-if="totalActivityCount > 0">
              開始 {{ result.activity.started }} · 完了 {{ result.activity.completed }}
              <template v-if="result.activity.aborted"> · 中断 {{ result.activity.aborted }}</template>
              <template v-if="result.activity.failed"> · 失敗 {{ result.activity.failed }}</template>
            </small>
            <small v-else>
              応答あたり平均 {{ result.totals.calls ? totalLabel(result.totals.total / result.totals.calls) : "—" }} tok
            </small>
          </article>

          <article class="kpi-card">
            <div class="kpi-top">
              <span>ツール呼び出し</span>
              <span v-if="result.totals.errors > 0" class="err-badge">失敗 {{ result.totals.errors }}</span>
            </div>
            <strong>{{ result.totals.tools.toLocaleString() }}</strong>
            <small>
              成功率 {{ assessment?.score !== null && assessment ? assessment.score + "%" : "—" }}
              · 結果取得 {{ rate(result.totals.knownResults, result.totals.tools) ?? "—" }}%
            </small>
          </article>

          <article class="kpi-card">
            <div class="kpi-top">
              <span>キャッシュ読取率</span>
              <small>入力+読取比</small>
            </div>
            <strong>{{ cacheRatio === null ? "—" : cacheRatio + "%" }}</strong>
            <small>
              読取 {{ totalLabel(result.totals.cacheRead) }} / 書込 {{ totalLabel(result.totals.cacheWrite) }} tok
            </small>
          </article>
        </div>

        <!-- Unified Trend Chart (Bucket-aware SVG Line OR Role Stacked Bars) -->
        <article class="insight-card timeline-full">
          <div class="card-heading">
            <div>
              <h3>利用推移</h3>
              <small>
                {{ chartMode === "trend" ? "選択期間と前期間（同日数）のトークン推移" : "メイン／サブエージェント別のトークン推移" }}
              </small>
            </div>
            <div class="chart-controls">
              <div class="segmented" role="group" aria-label="グラフ種別">
                <button :aria-pressed="chartMode === 'trend'" @click="chartMode = 'trend'">前期間比較</button>
                <button :aria-pressed="chartMode === 'roles'" @click="chartMode = 'roles'">役割別</button>
              </div>
              <div class="segmented" role="group" aria-label="集計粒度">
                <button :aria-pressed="bucket === 'day'" @click="bucket = 'day'">日別</button>
                <button :aria-pressed="bucket === 'week'" @click="bucket = 'week'">週別</button>
                <button :aria-pressed="bucket === 'month'" @click="bucket = 'month'">月別</button>
              </div>
            </div>
          </div>

          <template v-if="chartMode === 'trend'">
            <svg
              v-if="currentBuckets.some((p) => p.calls > 0)"
              viewBox="0 0 640 195"
              role="img"
              aria-label="期間トークンと前期間の推移"
            >
              <path v-for="y in [0, 60, 120, 180]" :key="y" :d="`M0 ${y}H640`" class="gridline" />
              <path :d="previousLinePath" class="previous-line" />
              <path :d="currentLinePath" class="current-line" />
              <circle
                v-for="(p, idx) in currentBuckets"
                :key="p.key"
                v-show="p.total !== null && p.calls > 0"
                :cx="currentBuckets.length === 1 ? 320 : (idx / (currentBuckets.length - 1)) * 640"
                :cy="180 - ((p.total ?? 0) / maxBucket) * 180"
                r="4.5"
                class="current-point"
              >
                <title>{{ p.key }}: {{ (p.total ?? 0).toLocaleString() }} tok ({{ p.calls }} 応答)</title>
              </circle>
            </svg>
            <p v-else class="muted-empty">この期間に取得できた記録がありません。</p>
            <div class="axis-labels">
              <span>{{ currentBuckets[0]?.key ?? "" }}</span>
              <span>最大 {{ totalLabel(maxBucket) }} tok</span>
              <span>{{ currentBuckets.at(-1)?.key ?? "" }}</span>
            </div>
            <div class="chart-legend">
              <span><b class="dot seg-cr" />選択期間</span>
              <span><b class="dot seg-sub" />前期間（同日数・破線）</span>
            </div>
          </template>

          <template v-else>
            <div class="period-bars">
              <button
                v-for="p in roleBuckets"
                :key="p.key"
                :title="`${p.key}: ${p.total === null ? '未取得' : p.total.toLocaleString() + ' tok'} (メイン ${p.main.toLocaleString()} / サブ ${p.sub.toLocaleString()})`"
                :style="{
                  height: Math.max(4, ((p.total ?? 0) / maxRoleBucket) * 145) + 'px',
                  opacity: p.total === null ? 0.2 : 1,
                }"
              >
                <i class="main" :style="{ height: (p.total ? (p.main / p.total) * 100 : 0) + '%' }" />
                <i class="sub" :style="{ height: (p.total ? (p.sub / p.total) * 100 : 0) + '%' }" />
                <i class="unknown" :style="{ height: (p.total ? (p.unknown / p.total) * 100 : 0) + '%' }" />
                <span>{{ p.key }}</span>
              </button>
            </div>
            <div class="axis-labels">
              <span>{{ roleBuckets[0]?.key ?? "" }}</span>
              <span>{{ roleBuckets.at(-1)?.key ?? "" }}</span>
            </div>
            <div class="chart-legend">
              <span><b class="dot seg-cr" />メイン</span>
              <span><b class="dot seg-sub" />サブエージェント</span>
              <span><b class="dot seg-unk" />区分未取得</span>
            </div>
          </template>
          <small class="card-foot">記録がない期間を利用ゼロとは扱いません。週・月の端は選択期間内のみ。</small>
        </article>

        <!-- Bottom 2-Column Row: Projects & Hourly Distribution -->
        <div class="overview-bottom-grid">
          <article class="insight-card">
            <div class="card-heading">
              <h3>プロジェクト／ワークスペース別</h3>
              <small>クリックで絞り込み</small>
            </div>
            <div v-for="g in result.byProject.slice(0, 8)" :key="g.key" class="bar-row">
              <button class="link-btn" :title="g.label" @click="project = g.key">{{ g.label }}</button>
              <div class="bar-track">
                <i :style="{ width: (rate(g.total, result.totals.total) ?? 0) + '%' }" />
              </div>
              <strong>{{ tokenLabel(g) }}</strong>
            </div>
            <p v-if="!result.byProject.length" class="muted-empty">プロジェクト別の記録がありません。</p>
          </article>

          <article class="insight-card">
            <div class="card-heading">
              <h3>時間帯別の利用分布</h3>
              <span v-if="hourlySeries.peak" class="peak-badge">
                ピーク {{ hourlySeries.peak.hour }}時 ({{ totalLabel(hourlySeries.peak.total) }})
              </span>
            </div>
            <div class="hour-bars" role="img" aria-label="24時間別のトークン分布">
              <div
                v-for="h in hourlySeries.rows"
                :key="h.hour"
                class="hour-col"
                :title="`${h.hour}時: ${h.known ? h.total.toLocaleString() + ' tok (' + h.calls + '応答)' : '未取得'}`"
              >
                <div class="hour-bar-wrap">
                  <i
                    :class="{ peak: hourlySeries.peak?.hour === h.hour, empty: !h.known }"
                    :style="{ height: h.known ? Math.max(6, (h.total / hourlySeries.max) * 100) + '%' : '3px' }"
                  />
                </div>
                <span :class="{ major: h.hour % 3 === 0 }">{{ h.hour % 3 === 0 ? h.hour : "" }}</span>
              </div>
            </div>
            <small class="card-foot">{{ result.timezone }} 基準 · 応答記録の時刻であり、実作業時間ではありません。</small>
          </article>
        </div>
      </template>

      <!-- =========================================================
           TAB 2: COMPARE / BREAKDOWN (内訳・コスト)
           ========================================================= -->
      <template v-else-if="layout === 'compare'">
        <div v-if="peers.length" class="peer-cards">
          <article>
            <h3>取得成功PCの合計</h3>
            <strong>
              {{
                peers.some((p) => p.data?.totals.calls)
                  ? totalLabel(peers.reduce((sum, p) => sum + (p.data?.totals.total ?? 0), 0))
                  : "未取得"
              }}
            </strong>
            <p>{{ peers.filter((p) => p.data).length }} / {{ peers.length }} PC · 重複ログを含む単純合計</p>
          </article>
          <article v-for="peer in peers" :key="peer.id">
            <h3>{{ peer.label }}</h3>
            <strong>{{ peer.data ? tokenLabel(peer.data.totals) : "—" }}</strong>
            <p>{{ peer.error || `${peer.data!.totals.tools} ツール呼び出し` }}</p>
          </article>
        </div>

        <div class="breakdown-grid">
          <article class="insight-card">
            <div class="card-heading">
              <h3>エージェント種類別</h3>
              <small>{{ result.byKind.length }} 種</small>
            </div>
            <div v-for="g in result.byKind" :key="g.key" class="detail-bar-item">
              <div class="mini-row">
                <button class="link-btn" @click="kind = g.key">{{ kindLabel(g.label) }}</button>
                <strong>{{ tokenLabel(g) }} <small>({{ g.calls.toLocaleString() }}応答 · ツール{{ g.tools }})</small></strong>
              </div>
              <div class="bar-track">
                <i :style="{ width: (g.total / maxKindTotal) * 100 + '%' }" />
              </div>
              <div class="sub-meta">
                <span>入力 {{ totalLabel(g.input) }}</span>
                <span>出力 {{ totalLabel(g.output) }}</span>
                <span>キャッシュ読取 {{ totalLabel(g.cacheRead) }}</span>
                <span v-if="g.errors" class="err-text">失敗 {{ g.errors }}</span>
              </div>
            </div>
            <p v-if="!result.byKind.length" class="muted-empty">エージェント別の記録がありません。</p>
          </article>

          <article class="insight-card">
            <div class="card-heading">
              <h3>設定単位（アカウント）別</h3>
              <small>{{ result.byAccount.length }} 件</small>
            </div>
            <div v-for="g in result.byAccount" :key="g.key" class="detail-bar-item">
              <div class="mini-row">
                <button class="link-btn" @click="account = g.key">{{ g.label }}</button>
                <strong>{{ tokenLabel(g) }} <small>({{ g.calls.toLocaleString() }}応答)</small></strong>
              </div>
              <div class="bar-track">
                <i :style="{ width: (g.total / maxAccountTotal) * 100 + '%' }" />
              </div>
              <div class="sub-meta">
                <span>ツール {{ g.tools.toLocaleString() }}</span>
                <span v-if="g.errors" class="err-text">失敗 {{ g.errors }}</span>
              </div>
            </div>
            <p v-if="!result.byAccount.length" class="muted-empty">設定単位別の記録がありません。</p>
          </article>

          <article class="insight-card full-span">
            <div class="card-heading">
              <h3>モデル別内訳</h3>
              <small>{{ result.byModel.length }} モデル</small>
            </div>
            <div v-if="result.byModel.length" class="model-table-wrap">
              <table class="model-table">
                <thead>
                  <tr>
                    <th>モデル</th>
                    <th>合計トークン</th>
                    <th>入力</th>
                    <th>出力</th>
                    <th>キャッシュ読取</th>
                    <th>応答数</th>
                    <th>構成比</th>
                  </tr>
                </thead>
                <tbody>
                  <tr v-for="g in result.byModel" :key="g.key">
                    <td>
                      <button class="link-btn" @click="model = g.label">{{ g.label }}</button>
                    </td>
                    <td><strong>{{ tokenLabel(g) }}</strong></td>
                    <td>{{ totalLabel(g.input) }}</td>
                    <td>{{ totalLabel(g.output) }}</td>
                    <td>{{ totalLabel(g.cacheRead) }}</td>
                    <td>{{ g.calls.toLocaleString() }}</td>
                    <td class="share-cell">
                      <div class="bar-track"><i :style="{ width: (g.total / maxModelTotal) * 100 + '%' }" /></div>
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
            <p v-else class="muted-empty">モデル別の記録がありません。</p>
          </article>
        </div>
      </template>

      <!-- =========================================================
           TAB 3: SESSIONS & TOOLS (セッション・ツール)
           ========================================================= -->
      <template v-else-if="layout === 'agents'">
        <div class="agents-top-grid">
          <article class="insight-card roles">
            <h3>メインとサブエージェント</h3>
            <div class="role-donut" :style="{ '--sub': (subRatio ?? 0) + '%' }">
              <div>
                <strong>{{ subRatio === null ? "—" : subRatio + "%" }}</strong>
                <small>サブ比率</small>
              </div>
            </div>
            <div v-for="g in result.byRole" :key="g.key" class="mini-row">
              <span>{{ roleName(g.key) }}</span>
              <strong>{{ tokenLabel(g) }} <small>({{ g.calls }}応答)</small></strong>
            </div>
          </article>

          <article class="insight-card">
            <div class="card-heading">
              <h3>ツール利用と成功率</h3>
              <span v-if="assessment && assessment.score !== null" class="tool-rate-pill">
                既知成功率 {{ assessment.score }}%（{{ assessment.success }}/{{ assessment.known }}）
              </span>
            </div>
            <div v-for="[name, count] in categories" :key="name" class="bar-row">
              <span>{{ categoryName(name) }}</span>
              <div class="bar-track">
                <i :style="{ width: (rate(count, result.totals.tools) ?? 0) + '%' }" />
              </div>
              <strong>{{ rate(count, result.totals.tools) ?? 0 }}%</strong>
            </div>
            <p v-if="!categories.length" class="muted-empty">取得できるツール呼び出しがありません。</p>

            <div class="tool-list-header">
              <h4>ツール・Skill・MCP 内訳（{{ filteredTools.length }}件）</h4>
              <label class="inline-check">
                <input v-model="onlyFailedTools" type="checkbox" /> 失敗ありのみ
              </label>
            </div>
            <div class="tool-scroll">
              <div v-for="t in filteredTools" :key="t.basis + ':' + t.category + ':' + t.name + ':' + t.nested" class="tool-row">
                <div class="mini-row">
                  <strong>{{ t.name }}</strong>
                  <span>
                    {{ t.calls }}回 · 成功 {{ t.success }} /
                    <b :class="{ 'err-text': t.failed > 0 }">失敗 {{ t.failed }}</b> / 未取得 {{ t.unknown }}
                  </span>
                </div>
                <small>
                  {{ categoryName(t.category) }} ·
                  {{
                    t.nested
                      ? "本文から推定（成功率の分母外）"
                      : t.basis === "inferred"
                        ? "SKILL.md読取から推定"
                        : "直接記録"
                  }}
                </small>
              </div>
              <p v-if="!filteredTools.length" class="muted-empty">該当するツール記録がありません。</p>
            </div>

            <details v-if="assessment" class="tool-rule-details">
              <summary>ツール成功率の計算条件</summary>
              <p>{{ USAGE_OVERVIEW_ASSESSMENT_RULE }}</p>
              <p>{{ USAGE_OVERVIEW_ASSESSMENT_LIMIT }}</p>
            </details>
          </article>
        </div>

        <article class="insight-card full-span">
          <div class="card-heading">
            <div>
              <h3>セッションと親子関係</h3>
              <small>全 {{ result.sessions.length }} セッション（クリックで詳細・絞り込み）</small>
            </div>
            <div class="chart-controls">
              <div class="segmented" role="group" aria-label="表示切替">
                <button :aria-pressed="sessionView === 'list'" @click="sessionView = 'list'">一覧</button>
                <button :aria-pressed="sessionView === 'tree'" @click="sessionView = 'tree'">親子ツリー</button>
              </div>
              <template v-if="sessionView === 'list'">
                <select v-model="sessionSort" aria-label="並び替え">
                  <option value="tokens">トークン順</option>
                  <option value="errors">失敗数順</option>
                  <option value="tools">ツール数順</option>
                  <option value="recent">最新順</option>
                </select>
                <label class="inline-check">
                  <input v-model="onlyFailedSessions" type="checkbox" /> 失敗ありのみ
                </label>
              </template>
            </div>
          </div>

          <div v-if="sessionView === 'tree'" class="parent-graph">
            <div v-for="group in parentGroups" :key="group.parent.key" class="parent-branch">
              <button
                class="session-node"
                :class="{ selected: selectedSession === group.parent.key }"
                @click="selectedSession = group.parent.key"
              >
                <small>{{ roleName(group.parent.role) }}</small>
                <strong>{{ kindLabel(group.parent.kind) }} / {{ group.parent.label }}</strong>
                <span>{{ group.parent.calls ? totalLabel(group.parent.total) + " tok" : "使用量未取得" }}</span>
              </button>
              <span v-if="group.children.length" class="connector" aria-hidden="true">→</span>
              <div v-if="group.children.length" class="child-nodes">
                <button
                  v-for="child in group.children"
                  :key="child.key"
                  class="session-node sub"
                  :class="{ selected: selectedSession === child.key }"
                  @click="selectedSession = child.key"
                >
                  <strong>{{ child.label }}</strong>
                  <span>{{ child.calls ? totalLabel(child.total) + " tok" : "使用量未取得" }} · {{ child.tools }} ツール</span>
                </button>
              </div>
            </div>
          </div>

          <div v-else class="session-map">
            <button
              v-for="s in sortedSessions"
              :key="s.key"
              :class="['session-node', s.role, { selected: selectedSession === s.key }]"
              @click="selectedSession = s.key"
            >
              <div class="node-head">
                <small>{{ s.parent ? "↳ " + (result.sessions.find((p) => p.key === s.parent)?.label ?? "親") : roleName(s.role) }}</small>
                <span v-if="s.errors" class="err-badge">失敗 {{ s.errors }}</span>
              </div>
              <strong>{{ kindLabel(s.kind) }} / {{ s.label }}</strong>
              <span>{{ s.calls ? totalLabel(s.total) + " tok" : "使用量未取得" }} · {{ s.tools }} ツール</span>
            </button>
            <p v-if="!sortedSessions.length" class="muted-empty">条件に一致するセッションがありません。</p>
          </div>

          <div v-if="selected" class="session-detail">
            <div class="card-heading">
              <div>
                <h4>{{ kindLabel(selected.kind) }} / {{ selected.label }}</h4>
                <small>{{ selected.project }} · {{ selected.account }} · {{ roleName(selected.role) }}</small>
              </div>
              <button
                data-assistant-action
                :disabled="busy"
                @click="sessionFilter = selected.key; sessionFilterLabel = selected.label"
              >
                このセッションに絞り込んで分析
              </button>
            </div>
            <div v-if="selected.calls && selectedBreakdown?.hasData" class="token-split-bar">
              <i class="seg-in" :style="{ width: selectedBreakdown.inputPct + '%' }" />
              <i class="seg-out" :style="{ width: selectedBreakdown.outputPct + '%' }" />
              <i class="seg-cr" :style="{ width: selectedBreakdown.cacheReadPct + '%' }" />
              <i class="seg-cw" :style="{ width: selectedBreakdown.cacheWritePct + '%' }" />
            </div>
            <p v-if="selected.calls">
              入力 {{ selected.input.toLocaleString() }} / 出力 {{ selected.output.toLocaleString() }} /
              キャッシュ読取 {{ selected.cacheRead.toLocaleString() }} / 書込 {{ selected.cacheWrite.toLocaleString() }}
            </p>
            <p v-else>この記録から消費トークンを取得できません。利用ゼロを意味しません。</p>
            <p>
              応答 {{ selected.calls }} · ツール {{ selected.tools }} · 結果取得 {{ selected.knownResults }} · 失敗 {{ selected.errors }} ·
              {{ new Date(selected.firstAt).toLocaleString() }} 〜 {{ new Date(selected.lastAt).toLocaleString() }}
            </p>
          </div>
        </article>
      </template>

      <!-- Shared Coverage / Limitations Disclosure -->
      <details class="coverage">
        <summary>取得範囲と欠損を確認（対応 5 種 / 未対応 {{ result.unsupportedKinds.length }} 種）</summary>
        <p>最大 400 日分の数値記録を保存。設定単位は認証アカウントの同一性を保証しません。</p>
        <div class="coverage-grid">
          <div v-for="c in result.coverage" :key="c.kind" class="coverage-item">
            <h4>{{ kindLabel(c.kind) }}</h4>
            <p>{{ c.files }} ファイル · 続き {{ c.pending }} · 読取不可 {{ c.missing }} · 不正 {{ c.invalid }} · 巨大行除外 {{ c.oversized }}</p>
            <small>{{ c.firstAt ? new Date(c.firstAt).toLocaleString() : "—" }} 〜 {{ c.lastAt ? new Date(c.lastAt).toLocaleString() : "—" }}</small>
          </div>
        </div>
        <p class="unsupported-note">
          集計未対応の種類: {{ result.unsupportedKinds.map(kindLabel).join("、") || "なし" }}。未対応は 0 とは扱いません。
        </p>
      </details>
    </template>
  </section>
</template>

<style scoped>
.insights {
  --insights-main: color-mix(in srgb, #62d8bd 65%, var(--soda-fg));
  --insights-sub: color-mix(in srgb, #9992ff 65%, var(--soda-fg));
  --insights-in: #5aa9ff;
  --insights-out: #f59e0b;
  --insights-cr: var(--insights-main);
  --insights-cw: #c084fc;
  --insights-panel: var(--soda-panel-bg, var(--soda-menu-bg, #172338));
  line-height: 1.55;
  display: grid;
  gap: 16px;
}
.toolbar-card,
.kpi-card,
.insight-card,
.live-quota-strip,
.peer-cards article,
.coverage {
  background: var(--insights-panel);
  border: 1px solid var(--soda-menu-border, #344259);
  border-radius: 14px;
  padding: 16px 18px;
  min-width: 0;
}
.toolbar-card {
  padding: 12px 16px;
}
.filter-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
}
.preset-group,
.segmented {
  display: inline-flex;
  background: color-mix(in srgb, var(--soda-bg) 75%, transparent);
  border: 1px solid var(--soda-menu-border);
  border-radius: 9px;
  padding: 2px;
  gap: 2px;
}
.preset-group button,
.segmented button {
  border: 0;
  background: transparent;
  padding: 5px 10px;
  font-size: 12px;
  border-radius: 7px;
}
.preset-group button[aria-pressed="true"],
.segmented button[aria-pressed="true"] {
  background: color-mix(in srgb, var(--soda-accent) 22%, var(--insights-panel));
  color: var(--soda-fg);
  font-weight: 600;
}
.range-pill {
  font-size: 13px;
  font-variant-numeric: tabular-nums;
  display: inline-flex;
  align-items: baseline;
  gap: 6px;
}
.range-pill small {
  font-size: 11px;
  opacity: 0.72;
}
.toolbar-actions {
  display: flex;
  gap: 6px;
  flex-wrap: wrap;
}
.insights button,
.insights input,
.insights select {
  font: inherit;
  font-size: 12px;
  color: inherit;
  background: var(--soda-bg);
  border: 1px solid var(--soda-menu-border, #41526b);
  border-radius: 8px;
  padding: 6px 10px;
  max-width: 100%;
  box-sizing: border-box;
}
.insights button {
  cursor: pointer;
}
.insights button.active {
  border-color: var(--soda-accent);
  background: color-mix(in srgb, var(--soda-accent) 16%, var(--soda-bg));
}
.insights button:focus-visible {
  outline: 2px solid var(--soda-accent);
  outline-offset: 2px;
}
.filter-chips {
  display: flex;
  gap: 6px;
  flex-wrap: wrap;
  margin-top: 10px;
}
.chip {
  font-size: 11px;
  padding: 3px 9px;
  border-radius: 999px;
  border-color: color-mix(in srgb, var(--soda-accent) 50%, var(--soda-menu-border));
  background: color-mix(in srgb, var(--soda-accent) 12%, transparent);
}
.chip-clear {
  font-size: 11px;
  padding: 3px 8px;
  border: 0;
  background: transparent;
  opacity: 0.75;
}
.insights-filters {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(145px, 1fr));
  gap: 10px;
  margin-top: 12px;
  padding-top: 12px;
  border-top: 1px solid var(--soda-menu-border);
}
.insights-filters label {
  display: grid;
  gap: 4px;
  font-size: 11px;
  color: color-mix(in srgb, var(--soda-fg) 76%, transparent);
}
.insights-filters input,
.insights-filters select {
  width: 100%;
}
.collection-state {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
  margin-top: 10px;
  padding-top: 8px;
  border-top: 1px solid color-mix(in srgb, var(--soda-menu-border) 60%, transparent);
  font-size: 11px;
  color: color-mix(in srgb, var(--soda-fg) 75%, transparent);
}
.status-dot.warning {
  color: var(--soda-warn-fg, #e3b85f);
}
.status-dot.collecting {
  color: var(--soda-accent);
}
.live-quota-strip {
  padding: 14px 16px;
  border-left: 3px solid var(--soda-accent);
}
.strip-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
  margin-bottom: 10px;
}
.strip-title {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.live-badge {
  font-size: 10px;
  font-weight: 700;
  letter-spacing: 0.8px;
  padding: 2px 8px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--soda-accent) 18%, transparent);
  color: var(--soda-accent);
}
.alert-toggle,
.inline-check {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  cursor: pointer;
}
.quota-alert {
  color: var(--soda-warn-fg);
  font-size: 12px;
  margin: 4px 0;
}
.quota-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
  gap: 12px;
}
.quota-item {
  display: grid;
  gap: 5px;
}
.quota-row {
  display: flex;
  justify-content: space-between;
  gap: 8px;
  font-size: 12px;
}
.quota-row strong.warn,
.err-text {
  color: var(--soda-warn-fg, #e3b85f);
}
.insights-metrics {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 14px;
}
.kpi-card {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.kpi-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  font-size: 12px;
  color: color-mix(in srgb, var(--soda-fg) 76%, transparent);
}
.kpi-card strong {
  font-size: 28px;
  line-height: 1.15;
  font-variant-numeric: tabular-nums;
}
.kpi-card .unit {
  font-size: 13px;
  font-weight: 400;
}
.kpi-card small {
  font-size: 11px;
  color: color-mix(in srgb, var(--soda-fg) 72%, transparent);
}
.delta-badge,
.err-badge,
.peak-badge,
.tool-rate-pill {
  font-size: 11px;
  padding: 2px 7px;
  border-radius: 999px;
  font-variant-numeric: tabular-nums;
}
.delta-badge {
  background: color-mix(in srgb, var(--soda-fg) 10%, transparent);
}
.delta-badge.up {
  color: var(--soda-warn-fg, #e3b85f);
  background: color-mix(in srgb, var(--soda-warn-fg, #e3b85f) 14%, transparent);
}
.delta-badge.down {
  color: var(--insights-main);
  background: color-mix(in srgb, var(--insights-main) 14%, transparent);
}
.err-badge {
  color: var(--soda-warn-fg, #e3b85f);
  background: color-mix(in srgb, var(--soda-warn-fg, #e3b85f) 15%, transparent);
}
.peak-badge,
.tool-rate-pill {
  color: var(--soda-accent);
  background: color-mix(in srgb, var(--soda-accent) 14%, transparent);
}
.token-split-bar {
  display: flex;
  height: 7px;
  border-radius: 999px;
  overflow: hidden;
  background: color-mix(in srgb, var(--soda-fg) 10%, transparent);
  margin: 2px 0;
}
.token-split-bar i {
  display: block;
  height: 100%;
}
.seg-in {
  background: var(--insights-in);
}
.seg-out {
  background: var(--insights-out);
}
.seg-cr {
  background: var(--insights-cr);
}
.seg-cw {
  background: var(--insights-cw);
}
.seg-sub {
  background: var(--insights-sub);
}
.seg-unk {
  background: #8794a8;
}
.token-legend,
.chart-legend {
  display: flex;
  gap: 10px;
  flex-wrap: wrap;
  font-size: 11px;
  color: color-mix(in srgb, var(--soda-fg) 76%, transparent);
}
.dot {
  display: inline-block;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  margin-right: 4px;
  vertical-align: middle;
}
.card-heading {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
  margin-bottom: 14px;
}
.card-heading h3,
.card-heading h4 {
  margin: 0;
  font-size: 15px;
}
.card-heading small {
  font-size: 11px;
  color: color-mix(in srgb, var(--soda-fg) 70%, transparent);
}
.chart-controls {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.insight-card svg {
  width: 100%;
  height: 200px;
  overflow: visible;
}
.gridline {
  stroke: var(--soda-menu-border, #33455a);
  stroke-width: 1;
}
.current-point {
  fill: var(--insights-main);
  stroke: var(--insights-panel);
  stroke-width: 1.5;
}
.current-line {
  fill: none;
  stroke: var(--insights-main);
  stroke-width: 2.5;
}
.previous-line {
  fill: none;
  stroke: var(--insights-sub);
  stroke-width: 2;
  stroke-dasharray: 6 5;
}
.axis-labels {
  display: flex;
  justify-content: space-between;
  font-size: 11px;
  color: color-mix(in srgb, var(--soda-fg) 70%, transparent);
  margin: 4px 0 8px;
}
.period-bars {
  display: flex;
  gap: 4px;
  height: 155px;
  align-items: end;
  padding-top: 10px;
}
.period-bars button {
  flex: 1;
  min-width: 4px;
  padding: 0;
  border: 0;
  border-radius: 3px 3px 0 0;
  position: relative;
  display: flex;
  flex-direction: column-reverse;
  background: #8794a8;
}
.period-bars i {
  display: block;
  width: 100%;
}
.period-bars i.main {
  background: var(--insights-main);
}
.period-bars i.sub {
  background: var(--insights-sub);
}
.period-bars i.unknown {
  background: #8794a8;
}
.period-bars span {
  display: none;
}
.period-bars button:hover span,
.period-bars button:focus span {
  display: block;
  position: absolute;
  bottom: 100%;
  left: 50%;
  transform: translateX(-50%);
  background: var(--soda-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 4px;
  padding: 2px 5px;
  white-space: nowrap;
  font-size: 10px;
  z-index: 2;
}
.card-foot {
  display: block;
  margin-top: 10px;
  font-size: 11px;
  color: color-mix(in srgb, var(--soda-fg) 68%, transparent);
}
.overview-bottom-grid,
.breakdown-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 16px;
}
.agents-top-grid {
  display: grid;
  grid-template-columns: minmax(0, 0.85fr) minmax(0, 1.4fr);
  gap: 16px;
}
.full-span {
  grid-column: 1 / -1;
}
.bar-row {
  display: grid;
  grid-template-columns: minmax(90px, 1.1fr) 1.6fr auto;
  align-items: center;
  gap: 10px;
  margin: 10px 0;
}
.bar-row strong {
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}
.link-btn {
  text-align: left;
  border: 0;
  background: transparent;
  padding: 2px 4px;
  border-radius: 5px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--soda-fg);
}
.link-btn:hover {
  background: color-mix(in srgb, var(--soda-accent) 14%, transparent);
  color: var(--soda-accent);
}
.bar-track {
  height: 9px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--soda-fg, #fff) 10%, transparent);
  overflow: hidden;
}
.bar-track i {
  height: 100%;
  display: block;
  border-radius: 999px;
  background: linear-gradient(90deg, var(--insights-main), var(--insights-sub));
}
.bar-track i.warn {
  background: var(--soda-warn-fg, #e3b85f);
}
.hour-bars {
  display: grid;
  grid-template-columns: repeat(24, minmax(0, 1fr));
  gap: 3px;
  height: 140px;
  align-items: end;
  padding-top: 8px;
}
.hour-col {
  display: flex;
  flex-direction: column;
  align-items: center;
  height: 100%;
  gap: 4px;
}
.hour-bar-wrap {
  flex: 1;
  width: 100%;
  display: flex;
  align-items: end;
}
.hour-bar-wrap i {
  width: 100%;
  border-radius: 3px 3px 0 0;
  background: color-mix(in srgb, var(--insights-main) 78%, transparent);
}
.hour-bar-wrap i.peak {
  background: var(--soda-accent);
}
.hour-bar-wrap i.empty {
  background: color-mix(in srgb, var(--soda-fg) 14%, transparent);
}
.hour-col span {
  font-size: 10px;
  height: 14px;
  color: color-mix(in srgb, var(--soda-fg) 68%, transparent);
}
.detail-bar-item {
  margin: 12px 0;
  display: grid;
  gap: 5px;
}
.mini-row {
  display: flex;
  gap: 10px;
  justify-content: space-between;
  align-items: center;
  font-size: 12px;
}
.mini-row small {
  font-weight: 400;
  color: color-mix(in srgb, var(--soda-fg) 68%, transparent);
}
.sub-meta {
  display: flex;
  gap: 10px;
  flex-wrap: wrap;
  font-size: 11px;
  color: color-mix(in srgb, var(--soda-fg) 68%, transparent);
}
.model-table-wrap {
  overflow-x: auto;
}
.model-table {
  width: 100%;
  border-collapse: collapse;
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}
.model-table th,
.model-table td {
  text-align: left;
  padding: 8px 10px;
  border-bottom: 1px solid color-mix(in srgb, var(--soda-menu-border) 65%, transparent);
}
.model-table th {
  font-size: 11px;
  color: color-mix(in srgb, var(--soda-fg) 70%, transparent);
  font-weight: 600;
}
.share-cell {
  min-width: 110px;
}
.role-donut {
  width: 164px;
  aspect-ratio: 1;
  border-radius: 50%;
  background: conic-gradient(var(--insights-sub) var(--sub), var(--insights-main) 0);
  margin: 8px auto 16px;
  display: grid;
  place-items: center;
}
.role-donut > div {
  width: 116px;
  aspect-ratio: 1;
  border-radius: 50%;
  background: var(--insights-panel);
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
}
.role-donut strong {
  font-size: 24px;
}
.tool-list-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  margin: 16px 0 8px;
  padding-top: 12px;
  border-top: 1px solid var(--soda-menu-border);
}
.tool-list-header h4 {
  margin: 0;
  font-size: 13px;
}
.tool-scroll {
  max-height: 240px;
  overflow-y: auto;
  display: grid;
  gap: 8px;
  padding-right: 4px;
}
.tool-row {
  padding: 8px 10px;
  border-radius: 8px;
  background: color-mix(in srgb, var(--soda-bg) 55%, transparent);
  border: 1px solid color-mix(in srgb, var(--soda-menu-border) 60%, transparent);
}
.tool-row small {
  font-size: 11px;
  color: color-mix(in srgb, var(--soda-fg) 68%, transparent);
}
.tool-rule-details {
  margin-top: 12px;
  font-size: 11px;
  color: color-mix(in srgb, var(--soda-fg) 72%, transparent);
}
.session-map {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(210px, 1fr));
  gap: 10px;
}
.session-node {
  display: grid;
  text-align: left;
  gap: 4px;
  padding: 10px 12px;
  border-color: var(--insights-main) !important;
  background: color-mix(in srgb, var(--soda-bg) 65%, transparent);
}
.session-node.sub {
  border-color: var(--insights-sub) !important;
  border-left-width: 4px !important;
}
.session-node.unknown {
  border-style: dashed !important;
}
.session-node.selected {
  outline: 2px solid var(--soda-accent);
}
.node-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 6px;
}
.session-node span,
.session-node small {
  font-size: 11px;
  overflow-wrap: anywhere;
}
.parent-graph {
  display: grid;
  gap: 12px;
}
.parent-branch {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
}
.child-nodes {
  display: flex;
  gap: 10px;
  flex-wrap: wrap;
}
.connector {
  font-size: 22px;
  color: var(--insights-sub);
}
.session-detail {
  padding: 14px 16px;
  border-radius: 10px;
  border: 1px solid color-mix(in srgb, var(--soda-accent) 40%, var(--soda-menu-border));
  background: color-mix(in srgb, var(--soda-accent) 8%, transparent);
  margin-top: 14px;
  display: grid;
  gap: 8px;
  font-size: 12px;
}
.session-detail p {
  margin: 0;
}
.peer-cards {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
  gap: 12px;
}
.peer-cards strong {
  font-size: 24px;
}
.coverage {
  font-size: 12px;
}
.coverage summary {
  cursor: pointer;
  font-weight: 600;
}
.coverage-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
  gap: 10px;
  margin: 10px 0;
}
.coverage-item {
  padding: 10px;
  border-radius: 8px;
  background: color-mix(in srgb, var(--soda-bg) 55%, transparent);
}
.coverage-item h4,
.coverage-item p {
  margin: 2px 0;
}
.unsupported-note,
.muted-empty,
.empty-banner,
.loading-banner {
  font-size: 12px;
  color: color-mix(in srgb, var(--soda-fg) 72%, transparent);
}
.error-banner {
  color: var(--soda-warn-fg, #e3b85f);
  font-size: 13px;
}
@media (max-width: 1020px) {
  .insights-metrics {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
@media (max-width: 780px) {
  .overview-bottom-grid,
  .breakdown-grid,
  .agents-top-grid {
    grid-template-columns: minmax(0, 1fr);
  }
}
@media (max-width: 560px) {
  .insights-metrics {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
