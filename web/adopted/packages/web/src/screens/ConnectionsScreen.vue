<script setup lang="ts">
import { computed, inject, onMounted, onBeforeUnmount, ref } from "vue";
import type { MachineRow } from "../../../../../src/machine-model";
import { ConnectionKey, NativeMachinesKey } from "../injection.js";
import { useMachinesStore } from "../store/machines.js";
import { useViewStore } from "../store/view.js";

const native = inject(NativeMachinesKey, null);
const conn = inject(ConnectionKey, null);
const machines = useMachinesStore();
const view = useViewStore();

const connections = computed(() => native?.catalog.value?.machines ?? []);
const records = computed(() => native?.records.value ?? []);
const error = computed(() => native?.error.value || (!native ? "外部接続の管理は利用できません。" : ""));
const ready = computed(() => native?.ready.value ?? false);
const showAdd = ref(false), sshLabel = ref(""), sshTarget = ref(""), sshSession = ref("");
const delegationForm = ref<HTMLElement | null>(null);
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

function openDelegation() {
  delegationForm.value?.scrollIntoView?.({ block: "start", behavior: "smooth" });
}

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

function openAppsFor(machineId: string) {
  machines.select(machineId);
  view.setScreen("apps");
}

function refresh() { void native?.refresh(); void loadDelegationState(); }
let timer: ReturnType<typeof setInterval> | undefined;
onMounted(() => { refresh(); timer = setInterval(refresh, 5000); });
onBeforeUnmount(() => { if (timer) clearInterval(timer); });

const stateName = (state: string) => ({ online: "接続済み", waiting: "接続待ち", connecting: "接続中",
  backoff: "要対応", disabled: "無効", pausing: "停止中", paused: "停止", stopping: "停止中", stopped: "停止" } as Record<string, string>)[state] ?? state;
const stateTone = (state: string) => state === "online" ? "ok" : state === "backoff" ? "warn" : "muted";
const operationName = (kind: string) => ({ add: "追加", replace: "接続設定の変更", rename: "名前の変更", enable: "有効化", disable: "無効化", reconnect: "再接続", remove: "削除" } as Record<string, string>)[kind] ?? kind;
const operationState = (state: string) => ({ accepted: "受付済み", checking: "確認中", saving: "保存中", publishing: "反映中", succeeded: "完了", failed: "失敗", cancelled: "取消済み", unknown: "結果不明" } as Record<string, string>)[state] ?? state;
</script>

<template>
  <section class="connections-screen" data-connections-screen aria-label="外部接続" @keydown.esc.stop>
    <header class="conn-head">
      <div class="conn-head-title">
        <h1>外部接続</h1>
        <p class="conn-sub">他 PC の操舵室（Sodashitsu）との SSH 接続・操作委譲を管理します。</p>
      </div>
      <div class="conn-head-actions">
        <button data-assistant-action type="button" class="c-btn primary" :disabled="!ready" @click="showAdd = !showAdd">
          {{ showAdd ? "フォームを閉じる" : "＋ 外部Sodashitsuを追加" }}
        </button>
        <button data-assistant-action type="button" class="c-btn" :disabled="!ready" @click="openDelegation">操作を委譲する</button>
        <button data-assistant-action type="button" class="c-btn" :disabled="!native" @click="refresh">更新</button>
      </div>
    </header>

    <div class="conn-body">
      <p v-if="error" class="conn-alert" role="alert">{{ error }}</p>

      <!-- Add SSH Connection Card -->
      <section v-if="showAdd" class="conn-card conn-card-accent">
        <div class="card-head">
          <h2>外部Sodashitsuを追加（SSH）</h2>
          <span class="pill muted">SSH 鍵認証</span>
        </div>
        <p class="card-desc">
          SSH で接続でき、相手側で Sodashitsu が起動している必要があります。認証には設定済みの SSH 鍵・ssh-agent を使います。
          相手からこの PC へ接続する場合は、下の「この PC の操作を委譲する」を使ってください。
        </p>
        <form class="conn-form" @submit.prevent="addConnection">
          <div class="form-grid">
            <label class="field">
              <span>接続名</span>
              <input v-model="sshLabel" required maxlength="128" placeholder="例: 自宅PC / 開発サーバー" :disabled="!ready" />
            </label>
            <label class="field">
              <span>SSH 接続先</span>
              <input v-model="sshTarget" required maxlength="1024" placeholder="user@host または SSH設定のHost名" :disabled="!ready" />
            </label>
            <label class="field field-wide">
              <span>接続先の状態フォルダ</span>
              <input v-model="sshSession" required maxlength="4096" placeholder="絶対パス（例: /home/user/.local/state/sodashitsu-rust）" :disabled="!ready" />
            </label>
          </div>
          <div class="form-actions">
            <button data-assistant-action type="submit" class="c-btn primary" :disabled="!ready">登録して接続</button>
            <button data-assistant-action type="button" class="c-btn" @click="showAdd = false">キャンセル</button>
          </div>
        </form>
      </section>

      <!-- Managed Connections -->
      <section class="conn-card">
        <div class="card-head">
          <h2>登録済みの接続</h2>
          <span class="pill">{{ connections.length }} 件</span>
        </div>
        <p v-if="!ready" class="empty-msg">接続先の一覧を確認しています…</p>
        <p v-else-if="!connections.length" class="empty-msg">登録された外部接続はありません。「＋ 外部Sodashitsuを追加」から登録できます。</p>
        <div v-else class="item-list">
          <article v-for="item in connections" :key="item.id" class="conn-item" :data-connection-id="item.id">
            <div class="item-main">
              <div class="item-top">
                <strong>{{ item.label }}</strong>
                <span class="pill" :class="stateTone(item.status)">{{ stateName(item.status) }}</span>
                <span class="pill muted">{{ item.target?.startsWith("reverse.") ? "リバース接続" : "SSH" }}</span>
              </div>
              <small v-if="item.target" class="mono-meta">{{ item.target }}</small>
              <small v-if="item.error" class="err-meta">{{ item.error }}</small>
            </div>
            <div class="item-actions">
              <button v-if="item.status === 'online'" type="button" class="c-btn" @click="openAppsFor(item.id)">アプリを開く</button>
              <button data-assistant-action type="button" class="c-btn" :disabled="!ready" @click="manage(item, item.enabled ? 'disable' : 'enable')">
                {{ item.enabled ? "無効化" : "有効化" }}
              </button>
              <button data-assistant-action type="button" class="c-btn danger" :disabled="!ready" @click="manage(item, 'remove')">登録削除</button>
            </div>
          </article>
        </div>
      </section>

      <!-- Recent Operations -->
      <section v-if="records.length" class="conn-card">
        <div class="card-head">
          <h2>操作の結果</h2>
          <span class="pill">{{ records.length }} 件</span>
        </div>
        <div class="item-list">
          <article v-for="item in records" :key="item.reference.operation_id" class="conn-item">
            <div class="item-main">
              <div class="item-top">
                <strong>{{ item.label }}</strong>
                <span class="pill muted">{{ operationName(item.kind) }}</span>
                <span class="pill">{{ item.action ? "応答待ち" : item.record ? operationState(item.record.status) : item.accepted === false ? "受付失敗" : "結果を確認してください" }}</span>
              </div>
              <small class="mono-meta">{{ item.error }} {{ item.record?.error }} {{ item.reference.operation_id }}</small>
            </div>
            <div class="item-actions">
              <button data-assistant-action type="button" class="c-btn" :disabled="!!item.action || item.accepted === false" @click="native?.status(item.reference.operation_id)">状態を確認</button>
              <button data-assistant-action type="button" class="c-btn" :disabled="!!item.action || !item.record?.cancel_allowed || item.cancelAttempted" @click="native?.cancel(item.reference.operation_id)">取消</button>
            </div>
          </article>
        </div>
      </section>

      <!-- Pending Pairing Requests -->
      <section class="conn-card" :class="{ 'conn-card-warn': pairingRequests.length > 0 }">
        <div class="card-head">
          <h2>承認待ちの申請</h2>
          <span class="pill" :class="{ warn: pairingRequests.length > 0 }">{{ pairingRequests.length }} 件</span>
        </div>
        <p v-if="pairingRequests.length" class="card-desc">相手の名前は自己申告です。意図した申請と確認できた場合だけコードを伝えてください。</p>
        <p v-else class="empty-msg">承認待ちの申請はありません。</p>
        <div v-if="pairingRequests.length" class="item-list">
          <article v-for="item in pairingRequests" :key="item.id" class="conn-item">
            <div class="item-main">
              <div class="item-top">
                <strong>{{ item.label || item.id }}</strong>
                <code v-if="(item as Record<string, unknown>).code" class="pairing-code">{{ (item as Record<string, unknown>).code }}</code>
                <span v-if="(item as Record<string, unknown>).address" class="pill muted">{{ (item as Record<string, unknown>).address }}</span>
              </div>
              <small v-if="item.fingerprint" class="mono-meta">{{ item.fingerprint }}</small>
              <small v-if="(item as Record<string, unknown>).expiresAt" class="mono-meta">有効期限: {{ (item as Record<string, unknown>).expiresAt }}</small>
            </div>
            <div class="item-actions">
              <button data-assistant-action type="button" class="c-btn danger" :disabled="!ready" @click="rejectPairing(item.id)">拒否</button>
            </div>
          </article>
        </div>
      </section>

      <!-- Active Delegations -->
      <section class="conn-card">
        <div class="card-head">
          <h2>操作を委譲している接続</h2>
          <span class="pill">{{ delegations.length }} 件</span>
        </div>
        <p v-if="!delegations.length" class="empty-msg">委譲中の接続はありません。</p>
        <div v-else class="item-list">
          <article v-for="item in delegations" :key="item.id" class="conn-item">
            <div class="item-main">
              <div class="item-top">
                <strong>{{ item.label || item.id }}</strong>
                <span class="pill ok">{{ item.status || "active" }}</span>
              </div>
              <small v-if="item.url" class="mono-meta">{{ item.url }}</small>
            </div>
            <div class="item-actions">
              <button data-assistant-action type="button" class="c-btn danger" :disabled="!ready" @click="revokeDelegation(item.id)">解除</button>
            </div>
          </article>
        </div>
      </section>

      <!-- Request Delegation Form -->
      <section ref="delegationForm" class="conn-card">
        <div class="card-head">
          <h2>この PC の操作を委譲する</h2>
        </div>
        <p v-if="delegationMessage" class="conn-info" role="status">{{ delegationMessage }}</p>
        <p class="card-desc">
          このセッション全体の操作を別の操舵室へ委譲します。操作する側の URL に申請し、相手側の「接続」画面に表示される 8 桁コードをここへ入力してください。
        </p>
        <form v-if="!requestId" class="conn-form" @submit.prevent="request">
          <div class="form-grid">
            <label class="field">
              <span>操作する側の URL</span>
              <input v-model="url" required placeholder="https://soda.example.com" :disabled="!ready" />
            </label>
            <label class="field">
              <span>この PC の名前</span>
              <input v-model="label" required maxlength="128" placeholder="例: 会社のノートPC" :disabled="!ready" />
            </label>
          </div>
          <div class="form-actions">
            <button data-assistant-action type="submit" class="c-btn primary" :disabled="!ready">接続を申請</button>
          </div>
        </form>
        <form v-else class="conn-form" @submit.prevent="confirm">
          <div class="form-grid">
            <label class="field">
              <span>相手に表示された 8 桁コード</span>
              <input v-model="code" required inputmode="numeric" pattern="[0-9]{8}" maxlength="8" autocomplete="off" placeholder="00000000" :disabled="!ready" />
            </label>
          </div>
          <div class="form-actions">
            <button data-assistant-action type="submit" class="c-btn primary" :disabled="!ready">コードを確認して委譲</button>
            <button data-assistant-action type="button" class="c-btn" @click="requestId = ''; code = '';">入力を戻す</button>
          </div>
        </form>
      </section>
    </div>
  </section>
</template>

<style scoped>
.connections-screen {
  height: 100%;
  min-height: 0;
  display: flex;
  flex-direction: column;
  color: var(--soda-fg, #f8f8f2);
  background: var(--soda-bg, #1e1f29);
}
.conn-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
  padding: 14px 22px;
  border-bottom: 1px solid var(--soda-menu-border, #44475a);
  background: color-mix(in srgb, var(--soda-menu-bg, #282a36) 55%, var(--soda-bg, #1e1f29));
  flex: none;
}
.conn-head-title h1 {
  margin: 0;
  font-size: 16px;
}
.conn-sub {
  margin: 3px 0 0;
  font-size: 12px;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 68%, transparent);
}
.conn-head-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.conn-body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 20px 22px 32px;
  display: flex;
  flex-direction: column;
  gap: 16px;
  max-width: 980px;
  width: 100%;
  box-sizing: border-box;
}
.conn-alert {
  margin: 0;
  padding: 10px 14px;
  border-radius: 9px;
  border: 1px solid color-mix(in srgb, var(--soda-warn-fg, #e3b85f) 55%, transparent);
  background: color-mix(in srgb, var(--soda-warn-fg, #e3b85f) 12%, var(--soda-menu-bg));
  color: var(--soda-warn-fg, #e3b85f);
  font-size: 12.5px;
}
.conn-info {
  margin: 0 0 8px;
  padding: 8px 12px;
  border-radius: 8px;
  border: 1px solid color-mix(in srgb, var(--soda-accent, #62d8bd) 50%, transparent);
  background: color-mix(in srgb, var(--soda-accent, #62d8bd) 12%, var(--soda-bg));
  color: var(--soda-accent, #62d8bd);
  font-size: 12.5px;
}
.conn-card {
  background: var(--soda-menu-bg, #282a36);
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 12px;
  padding: 16px 18px;
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.conn-card-accent {
  border-color: color-mix(in srgb, var(--soda-accent, #62d8bd) 55%, var(--soda-menu-border));
}
.conn-card-warn {
  border-color: color-mix(in srgb, var(--soda-warn-fg, #e3b85f) 60%, var(--soda-menu-border));
}
.card-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.card-head h2 {
  margin: 0;
  font-size: 14px;
}
.card-desc {
  margin: 0;
  font-size: 12.5px;
  line-height: 1.55;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 72%, transparent);
}
.empty-msg {
  margin: 0;
  font-size: 12.5px;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 58%, transparent);
}
.item-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.conn-item {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
  padding: 11px 14px;
  border-radius: 9px;
  background: var(--soda-bg, #1e1f29);
  border: 1px solid color-mix(in srgb, var(--soda-menu-border, #44475a) 75%, transparent);
}
.item-main {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
  flex: 1;
}
.item-top {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.item-top strong {
  font-size: 13.5px;
  overflow-wrap: anywhere;
}
.mono-meta {
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 11.5px;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 64%, transparent);
  overflow-wrap: anywhere;
}
.err-meta {
  font-size: 11.5px;
  color: var(--soda-warn-fg, #e3b85f);
}
.item-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}
.pill {
  font-size: 11px;
  padding: 2px 8px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--soda-fg, #f8f8f2) 10%, transparent);
  color: inherit;
  white-space: nowrap;
}
.pill.ok {
  background: color-mix(in srgb, var(--soda-accent, #62d8bd) 18%, transparent);
  color: var(--soda-accent, #62d8bd);
  font-weight: 600;
}
.pill.warn {
  background: color-mix(in srgb, var(--soda-warn-fg, #e3b85f) 20%, transparent);
  color: var(--soda-warn-fg, #e3b85f);
  font-weight: 600;
}
.pill.muted {
  opacity: 0.75;
}
.pairing-code {
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 14px;
  font-weight: 700;
  letter-spacing: 0.16em;
  padding: 2px 8px;
  border-radius: 6px;
  background: color-mix(in srgb, var(--soda-accent, #62d8bd) 16%, var(--soda-menu-bg));
}
.conn-form {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.form-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
  gap: 10px 14px;
}
.field {
  display: flex;
  flex-direction: column;
  gap: 5px;
  font-size: 12px;
}
.field-wide {
  grid-column: 1 / -1;
}
.field input {
  font: inherit;
  font-size: 13px;
  color: var(--soda-fg, #f8f8f2);
  background: var(--soda-bg, #1e1f29);
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 8px;
  padding: 7px 10px;
}
.field input:focus {
  outline: 2px solid color-mix(in srgb, var(--soda-accent, #62d8bd) 65%, transparent);
  outline-offset: 1px;
}
.form-actions {
  display: flex;
  gap: 8px;
  flex-wrap: wrap;
}
.c-btn {
  font: inherit;
  font-size: 12px;
  color: inherit;
  background: var(--soda-bg, #1e1f29);
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 7px;
  padding: 6px 12px;
  cursor: pointer;
  white-space: nowrap;
}
.c-btn:hover:not(:disabled) {
  background: var(--soda-menu-hover-bg, #343746);
}
.c-btn.primary {
  border-color: var(--soda-accent, #62d8bd);
  background: color-mix(in srgb, var(--soda-accent, #62d8bd) 20%, var(--soda-bg, #1e1f29));
  font-weight: 600;
}
.c-btn.danger:hover:not(:disabled) {
  border-color: #f38ba8;
  color: #f38ba8;
}
.c-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
</style>
