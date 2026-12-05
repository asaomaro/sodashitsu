<script setup lang="ts">
import { inject, onMounted, onBeforeUnmount, ref, watch } from "vue";
import type { AccountCostResult, AccountUsage } from "@sodashitsu/protocol";
import { ConnectionKey, NativeCompositionKey } from "../injection.js";
import { useViewStore } from "../store/view.js";
import { useMachinesStore } from "../store/machines.js";
import { useUsageStore } from "../store/usage.js";
import { LOCAL_MACHINE_ID } from "@sodashitsu/client-core";
import { AccountCostLoader } from "./accountCostLoader.js";
const props = defineProps<{ account: AccountUsage }>();
const emit = defineEmits<{ close: [] }>();
const conn = inject(ConnectionKey, null),
  dialog = ref<HTMLDialogElement | null>(null);
const result = ref<AccountCostResult | null>(null),
  busy = ref(false),
  error = ref("");
const native=inject(NativeCompositionKey,null), view=useViewStore(), machines=useMachinesStore(), usage=useUsageStore();
const pageVisible=ref(!document.hidden), loader=new AccountCostLoader();
function visibilityChanged() { pageVisible.value=!document.hidden; }
let disposed = false, revision = 0;
async function load() {
  const requestVersion=++revision;
  loader.invalidate(); result.value=null; error.value="";
  const key=props.account.accountKey, screenOwner=view.screen, machine=machines.selectedId;
  const connection=native?.client.localManagementConnection();
  const current=()=>!disposed && requestVersion===revision && pageVisible.value && view.screen===screenOwner &&
    view.connectionState==='open' && machine===LOCAL_MACHINE_ID && machines.selectedId===machine &&
    view.accountCostAccount?.accountKey===key && props.account.accountKey===key &&
    usage.accounts.some(account=>account.accountKey===key) && (!connection || connection());
  if(!conn || !current()) { busy.value=false; return; }
  busy.value=true;
  await loader.load(guard=>native ? native.client.readUsageAccountCost(key,guard) : conn.request("agent.account_cost",{accountKey:key}),
    current, value=>{result.value=value;},
    ()=>{error.value="コストを取得できません。接続とサーバーの対応状況を確認してください。";},
    ()=>{busy.value=false;});
}
onMounted(() => {
  dialog.value?.showModal();
  document.addEventListener('visibilitychange', visibilityChanged);
  void load();
});
watch([pageVisible,()=>view.screen,()=>view.connectionState,()=>machines.selectedId,()=>view.accountCostAccount?.accountKey,()=>usage.accounts.some(account=>account.accountKey===props.account.accountKey)],()=>{void load();});
onBeforeUnmount(() => {
  disposed=true; revision++; loader.invalidate();
  document.removeEventListener('visibilitychange', visibilityChanged);
  dialog.value?.close();
});
const money = (n: number | undefined) =>
  n === undefined
    ? "—"
    : `$${n.toLocaleString("en-US", { minimumFractionDigits: 4, maximumFractionDigits: 4 })}`;
</script>
<template>
  <dialog
    ref="dialog"
    class="account-cost-dialog"
    aria-label="アカウントのコスト"
    @cancel.prevent="emit('close')"
    @keydown.stop
    @keyup.stop
  >
    <header>
      <strong>{{ account.label }} · コスト</strong
      ><button data-assistant-action type="button" @click="emit('close')">閉じる</button>
    </header>
    <div class="account-cost-body">
      <p>
        この設定フォルダで確認できた保存済みセッションのUSD集計です。契約料金・請求額とは異なります。
      </p>
      <p>内訳のない金額は「不明」です。最後に使ったモデルやエフォートからの推定は行いません。</p>
      <p v-if="busy" role="status">読み込み中…</p>
      <p v-if="error" role="alert">{{ error }}</p>
      <template v-if="result && !result.scanning">
        <h3>{{ result.partial ? '確認できた記録USD（一部）' : '全体' }}</h3>
        <p data-account-cost-total>{{ money(result.totalUsd) }}</p>
        <p>{{ result.sessions }} セッション · コスト未取得 {{ result.unpricedSessions }} 件</p>
        <p v-if="result.totalUsd === undefined">
          記録にコストがありません。このエージェントやアカウントでは金額を取得できない場合があります。
        </p>
        <p v-if="result.partial" role="status">
          探索・読み取り上限または読めない記録があるため、一部の記録の集計です。
        </p>
        <section
          v-for="group in [
            { title: 'モデル別', rows: result.byModel },
            { title: 'エフォート別', rows: result.byEffort },
          ]"
          :key="group.title"
        >
          <h3>{{ group.title }}</h3>
          <table v-if="group.rows.length">
            <thead>
              <tr>
                <th>分類</th>
                <th>コスト (USD)</th>
                <th>セッション数</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="row in group.rows" :key="row.label">
                <td>{{ row.label }}</td>
                <td>{{ money(row.usd) }}</td>
                <td>{{ row.sessions }}</td>
              </tr>
            </tbody>
          </table>
          <p v-else>取得できる内訳がありません。</p>
        </section>
        <p>取得 {{ new Date(result.asOf).toLocaleString() }}</p>
      </template>
    </div>
    <footer>
      <button data-assistant-action type="button" :disabled="busy" @click="load">更新</button
      ><span>集計は最大10秒間キャッシュされます。</span>
    </footer>
  </dialog>
</template>
<style scoped>
.account-cost-dialog {
  width: min(52rem, calc(100vw - 2rem));
  max-height: calc(100dvh - 2rem);
  padding: 0;
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: var(--soda-shape-radius, 6px);
  color: var(--soda-fg, #f8f8f2);
  background: var(--soda-menu-bg, #282a36);
  overflow: hidden;
}
.account-cost-dialog[open] {
  display: flex;
  flex-direction: column;
}
header,
footer {
  flex: none;
  display: flex;
  align-items: center;
  gap: 0.75em;
  padding: 0.5em 0.75em;
}
header {
  border-bottom: 1px solid var(--soda-menu-border, #44475a);
}
header button {
  margin-left: auto;
}
.account-cost-body {
  padding: 0 0.75em 0.75em;
  overflow: auto;
  min-height: 0;
}
h3 {
  margin: 0.8em 0 0.3em;
}
p {
  margin: 0.5em 0;
}
table {
  width: 100%;
  border-collapse: collapse;
  font-variant-numeric: tabular-nums;
}
th,
td {
  text-align: left;
  padding: 0.4em;
  border-bottom: 1px solid var(--soda-menu-border, #44475a);
  overflow-wrap: anywhere;
}
th:not(:first-child),
td:not(:first-child) {
  text-align: right;
}
button {
  font: inherit;
  padding: 0.3em 0.7em;
  color: inherit;
  background: var(--soda-btn-bg, #44475a);
  border: 1px solid var(--soda-menu-border, #6272a4);
  border-radius: 4px;
  cursor: pointer;
}
footer {
  flex-wrap: wrap;
  font-size: 0.9em;
  border-top: 1px solid var(--soda-menu-border, #44475a);
}
@media (max-width: 600px) {
  .account-cost-dialog {
    width: calc(100vw - 0.5rem);
    max-height: calc(100dvh - 0.5rem);
  }
  button {
    min-height: 44px;
  }
}
</style>
