<script setup lang="ts">
import { computed, inject, onMounted, onBeforeUnmount, ref } from "vue";
import type { MachineRow } from "../../../../../src/machine-model";
import { ConnectionKey, NativeMachinesKey } from "../injection.js";
const native = inject(NativeMachinesKey, null);
const conn = inject(ConnectionKey, null);
const connections = computed(() => native?.catalog.value?.machines ?? []);
const records = computed(() => native?.records.value ?? []);
const error = computed(() => native?.error.value || (!native ? "外部接続の管理は利用できません。" : ""));
const ready = computed(() => native?.ready.value ?? false);
const showAdd = ref(false), sshLabel = ref(""), sshTarget = ref(""), sshSession = ref("");
const delegationForm = ref<HTMLFieldSetElement | null>(null);
const url = ref(""), label = ref(""), requestId = ref(""), code = ref("");
const delegationMessage = ref("");
const delegations = ref<Array<{ id: string; label?: string; url?: string; status?: string }>>([]);
const pairingRequests = ref<Array<{ id: string; label?: string; fingerprint?: string }>>([]);
async function loadDelegationState() {
  if (!conn) return;
  try {
    const res = (await conn.request("machine.delegations" as never, {} as never)) as { delegations?: typeof delegations.value };
    delegations.value = Array.isArray(res?.delegations) ? res.delegations : [];
  } catch { /* ignore */ }
  try {
    const res = (await conn.request("machine.pairing_requests" as never, {} as never)) as { requests?: typeof pairingRequests.value };
    pairingRequests.value = Array.isArray(res?.requests) ? res.requests : [];
  } catch { /* ignore */ }
}
async function request() {
  if (!conn) return;
  delegationMessage.value = "";
  try {
    const res = (await conn.request("machine.request_delegation" as never, { url: url.value.trim(), label: label.value.trim() } as never)) as { id?: string; requestId?: string };
    requestId.value = res?.requestId || res?.id || crypto.randomUUID();
    delegationMessage.value = "申請を送信しました。相手側に表示されたコードを入力してください。";
    await loadDelegationState();
  } catch {
    delegationMessage.value = "申請の送信に失敗しました。";
  }
}
async function confirm() {
  if (!conn) return;
  delegationMessage.value = "";
  try {
    await conn.request("machine.confirm_delegation" as never, { requestId: requestId.value, code: code.value.trim() } as never);
    requestId.value = "";
    code.value = "";
    delegationMessage.value = "操作委譲を確認しました。";
    await loadDelegationState();
  } catch {
    delegationMessage.value = "コードの確認に失敗しました。";
  }
}
async function revokeDelegation(id: string) {
  if (!conn) return;
  try {
    await conn.request("machine.revoke_delegation" as never, { delegationId: id } as never);
    await loadDelegationState();
  } catch { /* ignore */ }
}
async function rejectPairing(id: string) {
  if (!conn) return;
  try {
    await conn.request("machine.reject_pairing" as never, { requestId: id } as never);
    await loadDelegationState();
  } catch { /* ignore */ }
}
function openDelegation() { delegationForm.value?.scrollIntoView?.({ block: "start", behavior: "smooth" }); }
function addConnection() {
  if (native?.change({ kind: "add", label: sshLabel.value.trim(), target: sshTarget.value.trim(),
    remote_state_dir: sshSession.value.trim() }, sshLabel.value.trim())) {
    showAdd.value = false; sshLabel.value = ""; sshTarget.value = ""; sshSession.value = "";
  }
}
function manage(item: MachineRow, action: "enable" | "disable" | "remove") {
  if (action === "remove" && !window.confirm(`「${item.label}」の接続登録を削除しますか？ 作業中のプロセスは停止しません。`)) return;
  native?.change({ kind: action, machine_id: item.id }, item.label);
}
function refresh() { void native?.refresh(); void loadDelegationState(); }
let timer: ReturnType<typeof setInterval> | undefined;
onMounted(() => { refresh(); timer = setInterval(refresh, 5000); });
onBeforeUnmount(() => { if (timer) clearInterval(timer); });
const stateName = (state: string) => ({ online: "接続済み", waiting: "接続待ち", connecting: "接続中",
  backoff: "要対応", disabled: "無効", pausing: "停止中", paused: "停止", stopping: "停止中", stopped: "停止" } as Record<string, string>)[state] ?? state;
const operationName = (kind: string) => ({add:'追加',replace:'接続設定の変更',rename:'名前の変更',enable:'有効化',disable:'無効化',reconnect:'再接続',remove:'削除'} as Record<string,string>)[kind] ?? kind;
const operationState = (state: string) => ({accepted:'受付済み',checking:'確認中',saving:'保存中',publishing:'反映中',succeeded:'完了',failed:'失敗',cancelled:'取消済み',unknown:'結果不明'} as Record<string,string>)[state] ?? state;
</script><template>
  <section class="connections-screen" aria-label="外部接続" @keydown.esc.stop>
    <header>
      <h1>外部接続</h1>
      <button data-assistant-action :disabled="!ready" @click="showAdd = !showAdd">外部Sodashitsuを追加</button>
      <button data-assistant-action :disabled="!ready" @click="openDelegation">操作を委譲する</button>
      <button data-assistant-action :disabled="!native" @click="refresh">更新</button>
    </header>
    <p>
      このSodashitsuの外部接続を管理します。別のマシンを表示中でも、管理対象はこのサーバーです。
    </p>
    <p v-if="error" role="alert">{{ error }}</p>
    <fieldset v-if="showAdd" :disabled="!ready">
      <legend>外部Sodashitsuを追加（SSH）</legend>
      <p>
        SSHで接続でき、相手側でSodashitsuが起動している必要があります。認証には設定済みのSSH鍵・ssh-agentを使います。
      </p>
      <p>相手からこのPCへ接続する場合は、相手側の画面で「操作を委譲する」を選んでください。</p>
      <form @submit.prevent="addConnection">
        <label>接続名<input v-model="sshLabel" required maxlength="128" /></label>
        <label
          >SSH接続先<input
            v-model="sshTarget"
            required
            maxlength="1024"
            placeholder="user@host または SSH設定のHost名"
        /></label>
        <label
          >接続先の状態フォルダ<input
            v-model="sshSession"
            required
            maxlength="4096"
            placeholder="絶対パス"
        /></label>
        <button data-assistant-action>登録して接続</button>
        <button data-assistant-action type="button" @click="showAdd = false">キャンセル</button>
      </form>
      <p>登録後、接続状態を一覧に表示します。接続できない場合も登録は残ります。</p>
    </fieldset>
    <fieldset :disabled="!ready">
      <legend>操作する接続</legend>
      <p v-if="!ready">接続先の一覧を確認しています。</p>
      <p v-else-if="!connections.length">登録された接続はありません。</p>
      <article v-for="item in connections" :key="item.id" :data-connection-id="item.id">
        <strong>{{ item.label }}</strong
        ><span
          >{{ item.target?.startsWith('reverse.') ? 'リバース接続' : 'SSH' }} · {{ stateName(item.status) }}</span
        >
        <small>{{ item.target }} {{ item.error }}</small>
        <div>
          <button data-assistant-action @click="manage(item, item.enabled ? 'disable' : 'enable')">
            {{ item.enabled ? "無効化" : "有効化" }}</button
          ><button data-assistant-action @click="manage(item, 'remove')">登録削除</button>
        </div>
      </article>
    </fieldset>
    <fieldset v-if="records.length">
      <legend>操作の結果</legend>
      <article v-for="item in records" :key="item.reference.operation_id">
        <strong>{{ item.label }}</strong><span>{{ operationName(item.kind) }} · {{ item.action ? '応答待ち' : item.record ? operationState(item.record.status) : item.accepted === false ? "受付失敗" : "結果を確認してください" }}</span>
        <small>{{ item.error }} {{ item.record?.error }} {{ item.reference.operation_id }}</small>
        <button data-assistant-action :disabled="!!item.action || item.accepted === false" @click="native?.status(item.reference.operation_id)">状態を確認</button>
        <button data-assistant-action :disabled="!!item.action || !item.record?.cancel_allowed || item.cancelAttempted" @click="native?.cancel(item.reference.operation_id)">取消</button>
      </article>
    </fieldset>
    <fieldset :disabled="!ready">
      <legend>操作を委譲している接続</legend>
      <p v-if="!delegations.length">委譲中の接続はありません。</p>
      <article v-for="item in delegations" :key="item.id">
        <strong>{{ item.label || item.id }}</strong>
        <small v-if="item.url">{{ item.url }}</small>
        <span>{{ item.status || "active" }}</span>
        <button data-assistant-action type="button" @click="revokeDelegation(item.id)">解除</button>
      </article>
    </fieldset>
    <fieldset :disabled="!ready">
      <legend>承認待ちの申請 ({{ pairingRequests.length }})</legend>
      <p v-if="pairingRequests.length">相手の名前は自己申告です。意図した申請と確認できた場合だけコードを伝えてください。</p>
      <p v-if="!pairingRequests.length">承認待ちの申請はありません。</p>
      <article v-for="item in pairingRequests" :key="item.id">
        <strong>{{ item.label || item.id }}</strong>
        <code v-if="(item as Record<string, unknown>).code" class="pairing-code">{{ (item as Record<string, unknown>).code }}</code>
        <span v-if="(item as Record<string, unknown>).address">{{ (item as Record<string, unknown>).address }}</span>
        <small>{{ item.fingerprint }}</small>
        <small v-if="(item as Record<string, unknown>).expiresAt">有効期限: {{ (item as Record<string, unknown>).expiresAt }}</small>
        <button data-assistant-action type="button" @click="rejectPairing(item.id)">拒否</button>
      </article>
    </fieldset>
    <fieldset ref="delegationForm" :disabled="!ready">
      <legend>このPCの操作を委譲する</legend>
      <p v-if="delegationMessage">{{ delegationMessage }}</p>
      <p>
        このセッション全体の操作を委譲します。操作する側のURLに申請し、相手側の「その他 →
        外部接続」に表示されるコードをここへ入力してください。
      </p>
      <form v-if="!requestId" @submit.prevent="request">
        <label
          >操作する側のURL<input
            v-model="url"
            required
            placeholder="https://soda.example.com" /></label
        ><label>このPCの名前<input v-model="label" required maxlength="128" /></label
        ><button data-assistant-action>接続を申請</button>
      </form>
      <form v-else @submit.prevent="confirm">
        <label
          >相手に表示された8桁コード<input
            v-model="code"
            required
            inputmode="numeric"
            pattern="[0-9]{8}"
            maxlength="8"
            autocomplete="off" /></label
        ><button data-assistant-action>コードを確認して委譲</button
        ><button data-assistant-action
          type="button"
          @click="
            requestId = '';
            code = '';
          "
        >
          入力を戻す
        </button>
      </form>
    </fieldset>
  </section>
</template>
<style scoped>
.connections-screen {
  height: 100%;
  min-height: 0;
  overflow: auto;
  padding: 16px;
  box-sizing: border-box;
  color: var(--soda-fg);
  background: var(--soda-bg);
}
header,
article > div,
form {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
h1 {
  margin: 0;
  flex: 1;
}
fieldset {
  margin: 16px 0;
  border: 1px solid var(--soda-menu-border);
  min-width: 0;
}
article {
  display: flex;
  gap: 8px;
  align-items: center;
  flex-wrap: wrap;
  padding: 10px 0;
  border-bottom: 1px solid var(--soda-menu-border);
}
article strong {
  overflow-wrap: anywhere;
}
article small {
  flex-basis: 100%;
}
button,
input {
  color: var(--soda-fg);
  background: var(--soda-input-bg);
  border: 1px solid var(--soda-menu-border);
  border-radius: 4px;
  padding: 6px;
}
label {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.pairing-code {
  font-family: monospace;
  font-size: 1.2em;
  letter-spacing: 0.15em;
}
p[role="alert"] {
  color: var(--soda-warn-fg);
}
</style>
