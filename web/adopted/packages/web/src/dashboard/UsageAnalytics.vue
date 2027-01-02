<script setup lang="ts">
import { computed, inject, onBeforeUnmount, ref, watch } from "vue";
import type { AccountCostResult, UsageReport, UsageInsightsParams } from "@sodashitsu/protocol";
import { ConnectionKey, NativeCompositionKey } from "../injection.js";
import { useViewStore } from "../store/view.js";
import { useMachinesStore } from "../store/machines.js";
import { LOCAL_MACHINE_ID } from "@sodashitsu/client-core";
import { AccountCostLoader } from "./accountCostLoader.js";
import { useUsageStore } from "../store/usage.js";
import UsageInsightsPanel from "./UsageInsightsPanel.vue";
import UsageAccountCost from "./UsageAccountCost.vue";
import AgentUsageReport from "./AgentUsageReport.vue";
const screen = ref<"overview" | "compare" | "agents" | "report">("overview"),
  insightSelection = ref<UsageInsightsParams | null>(null),
  historyRange = ref<{ from: string; to: string } | null>(null);
const usage = useUsageStore(),
  conn = inject(ConnectionKey, null);
const native = inject(NativeCompositionKey, null), view = useViewStore(), machines = useMachinesStore();
const pageVisible = ref(!document.hidden), loader = new AccountCostLoader();
function visibilityChanged() { pageVisible.value = !document.hidden; }
document.addEventListener('visibilitychange', visibilityChanged);
const selectedAccountLabel = computed(
  () => usage.accounts.find((a) => a.accountKey === accountKey.value)?.label ?? "選択なし",
);
const accountKey = ref(""),
  cost = ref<AccountCostResult | null>(null),
  costBusy = ref(false),
  error = ref("");
let version = 0,
  disposed = false;
let reportRevision=0, reportAbort:AbortController|null=null;
function retireReport() { reportRevision++; reportAbort?.abort(); reportAbort=null; reportBusy.value=false; }
onBeforeUnmount(() => {
  disposed = true;
  retireReport();
  version++;
  loader.invalidate();
  document.removeEventListener('visibilitychange', visibilityChanged);
});
watch(
  () => usage.accounts,
  (accounts) => {
    if (accountKey.value && !accounts.some((a) => a.accountKey === accountKey.value)) {
      accountKey.value = "";
      cost.value = null;
    }
    if (!accountKey.value && screen.value === "compare" && accounts.length > 0) {
      accountKey.value = accounts[0]!.accountKey;
    }
  },
  { immediate: true },
);
watch(screen, (next) => {
  if (next === "compare" && !accountKey.value && usage.accounts.length > 0) {
    accountKey.value = usage.accounts[0]!.accountKey;
  }
});
async function loadCost() {
  const requestVersion = ++version;
  loader.invalidate(); cost.value = null; error.value = "";
  const key = accountKey.value, screenOwner = view.screen, machine = machines.selectedId;
  const connection = native?.client.localManagementConnection();
  const current = () => !disposed && requestVersion === version && !!key && accountKey.value === key &&
    screen.value === 'compare' && pageVisible.value && view.screen === screenOwner &&
    view.connectionState === 'open' && machines.selectedId === machine && machine === LOCAL_MACHINE_ID &&
    usage.accounts.some(a => a.accountKey === key) && (!connection || connection());
  if (!conn || !current()) { costBusy.value = false; return; }
  costBusy.value = true;
  await loader.load(
    guard => native ? native.client.readUsageAccountCost(key, guard) : conn.request("agent.account_cost", {accountKey:key}),
    current, value => { cost.value = value; },
    () => { error.value = "アカウントの記録を取得できませんでした。"; },
    () => { costBusy.value = false; },
  );
}
watch([accountKey, screen, pageVisible, () => view.screen, () => view.connectionState, () => machines.selectedId], () => { void loadCost(); });
const reportKind = ref<"claude" | "codex" | "muse" | "agy" | "copilot">("codex"),
  model = ref(""),
  report = ref<UsageReport | null>(null),
  reportBusy = ref(false),
  reportError = ref("");
const reportScope = ref("");
const reportAvailable=computed(()=>!!native && pageVisible.value && view.screen==='dashboard' && view.connectionState==='open' && machines.selectedId===LOCAL_MACHINE_ID);
async function generate() {
  if (!conn || !native || reportBusy.value || screen.value !== 'report' || !pageVisible.value ||
      view.screen !== 'dashboard' || view.connectionState !== 'open' || machines.selectedId !== LOCAL_MACHINE_ID) return;
  const key=accountKey.value || null, insights=insightSelection.value ? {...insightSelection.value} : null;
  const kind=reportKind.value, selectedModel=model.value.trim(), machine=machines.selectedId;
  const accountLabel=key ? usage.accounts.find(a=>a.accountKey===key)?.label : undefined;
  if(key && !accountLabel) { reportError.value='選択したアカウントは利用できません。'; return; }
  const owner=native.client.localManagementConnection(), revision=++reportRevision, abort=new AbortController();
  reportAbort=abort; reportBusy.value=true; reportError.value='';
  const current=()=>!disposed && reportRevision===revision && !abort.signal.aborted && owner() &&
    pageVisible.value && view.screen==='dashboard' && view.connectionState==='open' &&
    machines.selectedId===machine && machine===LOCAL_MACHINE_ID && screen.value==='report';
  const description='現在のpane'+(accountLabel?` + 選択アカウント ${accountLabel}`:'')+
    (insights?` · 履歴 ${insights.from}〜${insights.to} ${insights.timezone}`:'');
  try {
    const value=await native.client.generateUsageReport({kind,model:selectedModel,accountKey:key,insights},current,abort.signal);
    if(current()) { report.value=value; reportScope.value=description; }
  } catch(error) {
    if(current()) reportError.value=typeof error==='object'&&error!==null&&'code' in error&&error.code==='outcome_unknown'
      ? '生成結果は不明です。自動で再送しません。' : 'レポートを生成できませんでした。選択したエージェントのログインとモデル設定、接続を確認してください。';
  } finally {
    if(reportRevision===revision) { reportBusy.value=false; reportAbort=null; }
  }
}
watch([screen,pageVisible,()=>view.screen,()=>view.connectionState,()=>machines.selectedId,accountKey,insightSelection],()=>retireReport(),{flush:'sync'});
const tabs: { id: "overview" | "compare" | "agents" | "report"; label: string; hint: string }[] = [
  { id: "overview", label: "概要", hint: "KPI・推移・制限" },
  { id: "compare", label: "内訳・コスト", hint: "USD・種類・モデル" },
  { id: "agents", label: "セッション・ツール", hint: "親子・ツール成功率" },
  { id: "report", label: "AI レポート", hint: "5軸の定性分析" },
];
</script>
<template>
  <section class="analytics" aria-label="エージェント利用分析" data-usage-analytics-panel>
    <nav class="analysis-navigation" aria-label="利用分析の画面">
      <button
        v-for="tab in tabs"
        :key="tab.id"
        :aria-pressed="screen === tab.id"
        @click="screen = tab.id"
      >
        <span class="tab-label">{{ tab.label }}</span>
        <small class="tab-hint">{{ tab.hint }}</small>
      </button>
    </nav>
    <UsageInsightsPanel
      v-show="screen !== 'report'"
      :layout="screen"
      :active="screen !== 'report'"
      @loaded="historyRange = $event"
      @insights="insightSelection = $event"
    >
      <template #compare-top>
        <UsageAccountCost
          v-if="screen === 'compare'"
          :accounts="usage.accounts"
          :selected="accountKey"
          :cost="cost"
          :busy="costBusy"
          :error="error"
          @select="accountKey = $event"
          @refresh="loadCost"
        />
      </template>
    </UsageInsightsPanel>
    <section v-show="screen === 'report'" class="agent-analysis" data-agent-analysis>
      <header class="analysis-heading">
        <span class="eyebrow">AGENT ANALYSIS</span>
        <h2>作業と利用の傾向を、次の改善につなげる</h2>
        <p>現在の取り組み、使われ方、改善案を 5 軸の観点でまとめたレポートを作成します。</p>
      </header>
      <section class="report-settings" aria-label="レポート生成設定">
        <div class="report-controls">
          <label
            >分析エージェント<select v-model="reportKind" :disabled="reportBusy">
              <option value="codex">Codex</option>
              <option value="claude">Claude Code</option><option value="muse">Muse Code</option><option value="agy">Antigravity CLI</option><option value="copilot">GitHub Copilot CLI</option>
            </select></label
          ><label
            >モデル<input
              v-model="model"
              :disabled="reportBusy"
              maxlength="100"
              placeholder="空欄は既定モデル" /></label
          ><label
            >コストの対象<select
              v-model="accountKey"
              :disabled="reportBusy"
              data-report-account
            >
              <option value="">追加しない</option>
              <option v-for="a in usage.accounts" :key="a.accountKey" :value="a.accountKey">
                {{ a.label }}
              </option>
            </select></label
          ><button data-assistant-action
            class="generate-report"
            data-generate-usage-report
            :disabled="reportBusy || !reportAvailable"
            @click="generate"
          >
            {{ reportBusy ? "分析中…" : "レポートを生成" }}
          </button>
        </div>
        <p class="scope-caption">
          対象は現在接続PC ·
          {{ insightSelection ? `${insightSelection.from}〜${insightSelection.to} ${insightSelection.timezone}` : "現在のペイン" }} ·
          コスト {{ selectedAccountLabel }}
        </p>
        <p v-if="machines.selectedId !== LOCAL_MACHINE_ID" class="scope-caption">別のPCでの生成は未対応です。</p>
        <p class="scope-caption">現在の作業の抜粋を生成先へ渡します。モデルの利用が発生します。</p>
        <details>
          <summary>分析対象と送信する情報</summary>
          <p>
            概要で取得した期間・条件と現在の作業を、選択したログイン済みエージェントで分析します。現在のエージェントの直近会話の限定抜粋、作業項目、保存済み要約を生成先へ渡します。モデルの利用が発生します。別PCの比較結果は含めません。画面を開くだけではモデルを呼びません。
          </p>
        </details>
      </section>
      <p v-if="reportBusy" class="analysis-status" role="status">
        現在の取り組みと利用データを分析しています…
      </p>
      <p v-if="reportError" role="alert">{{ reportError }}</p>
      <AgentUsageReport v-if="report" :report="report" :scope="reportScope" />
      <section v-else-if="!reportBusy" class="report-empty">
        <div class="empty-symbol" aria-hidden="true">◈</div>
        <h3>取り組みと、次の一手を見渡す</h3>
        <p>レポートを生成すると、根拠のある作業状況と利用傾向を、読みやすいカードで表示します。</p>
        <div class="report-preview-labels">
          <span>01 現在の取り組み</span><span>02 使われ方</span><span>03 改善案</span
          ><span>04 取得範囲と限界</span>
        </div>
      </section>
    </section>
  </section>
</template>
<style scoped>
.analytics {
  max-width: 104rem;
  margin: auto;
  line-height: 1.6;
  min-width: 0;
}
.analysis-navigation {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 8px;
  margin: 6px 0 18px;
  padding: 5px;
  background: color-mix(in srgb, var(--soda-menu-bg) 80%, transparent);
  border: 1px solid var(--soda-menu-border);
  border-radius: 14px;
}
.analysis-navigation button {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 2px;
  text-align: left;
  background: transparent;
  border: 1px solid transparent;
  border-radius: 10px;
  padding: 10px 14px;
  transition: background 0.15s ease, border-color 0.15s ease;
}
.analysis-navigation button:hover:not([aria-pressed="true"]) {
  background: color-mix(in srgb, var(--soda-fg) 6%, transparent);
}
.tab-label {
  font-size: 14px;
  font-weight: 600;
}
.tab-hint {
  font-size: 11px;
  color: color-mix(in srgb, var(--soda-fg) 65%, transparent);
}
button,
select,
input {
  font: inherit;
  color: inherit;
  background: var(--soda-menu-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 9px;
  padding: 9px 14px;
  min-width: 0;
  max-width: 100%;
  box-sizing: border-box;
}
button {
  cursor: pointer;
}
button:focus-visible,
input:focus-visible,
select:focus-visible {
  outline: 2px solid var(--soda-accent);
  outline-offset: 3px;
}
button:disabled {
  opacity: 0.55;
  cursor: default;
}
.analysis-navigation button[aria-pressed="true"] {
  border-color: color-mix(in srgb, var(--soda-accent) 65%, var(--soda-menu-border));
  background: color-mix(in srgb, var(--soda-accent) 16%, var(--soda-menu-bg));
}
.analysis-navigation button[aria-pressed="true"] .tab-hint {
  color: color-mix(in srgb, var(--soda-fg) 82%, transparent);
}
.analysis-heading {
  margin: 20px 0;
}
.eyebrow {
  font-size: 11px;
  letter-spacing: 2px;
  color: var(--soda-accent);
}
.analysis-heading h2 {
  font-size: clamp(20px, 2.6vw, 28px);
  line-height: 1.4;
  margin: 6px 0;
}
.analysis-heading p,
.scope-caption,
details,
.report-empty p {
  color: color-mix(in srgb, var(--soda-fg) 76%, transparent);
}
.report-settings {
  padding: 20px;
  border: 1px solid var(--soda-menu-border);
  border-radius: 16px;
  background: var(--soda-menu-bg);
}
.report-controls {
  display: flex;
  flex-wrap: wrap;
  gap: 14px;
  align-items: end;
}
.report-controls label {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 4px;
  font-size: 12px;
  flex: 1;
  min-width: 130px;
  max-width: 260px;
}
.report-controls input,
.report-controls select {
  width: 100%;
  background: var(--soda-bg);
}
.generate-report {
  border-color: var(--soda-accent);
  background: color-mix(in srgb, var(--soda-accent) 18%, var(--soda-bg));
  font-weight: 600;
}
.scope-caption,
details {
  font-size: 12px;
}
.scope-caption {
  margin: 12px 0 6px;
}
summary {
  cursor: pointer;
}
.analysis-status {
  padding: 16px;
  border-left: 3px solid var(--soda-accent);
  background: color-mix(in srgb, var(--soda-accent) 7%, transparent);
}
.report-empty {
  text-align: center;
  padding: 40px 24px;
  border: 1px dashed var(--soda-menu-border);
  border-radius: 16px;
  margin-top: 20px;
  background: color-mix(in srgb, var(--soda-accent) 3%, var(--soda-menu-bg));
}
.empty-symbol {
  font-size: 42px;
  color: var(--soda-accent);
}
.report-preview-labels {
  display: flex;
  justify-content: center;
  gap: 12px;
  flex-wrap: wrap;
  margin-top: 22px;
}
.report-preview-labels span {
  border: 1px solid var(--soda-menu-border);
  border-radius: 10px;
  padding: 8px 14px;
  font-size: 12px;
}
@media (max-width: 780px) {
  .analysis-navigation {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
@media (max-width: 680px) {
  .report-settings {
    padding: 16px;
  }
  .report-controls {
    gap: 10px;
  }
  .report-controls label {
    min-width: 120px;
    max-width: 100%;
  }
  .generate-report {
    width: 100%;
  }
  .report-empty {
    padding: 26px 16px;
  }
  .report-preview-labels {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
</style>
