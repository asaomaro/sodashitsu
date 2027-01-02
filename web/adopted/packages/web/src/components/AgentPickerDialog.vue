<script setup lang="ts">
import { computed, inject, nextTick, ref, watch } from "vue";
import type { AssistantModelCatalog } from "@sodashitsu/protocol";
import { ConnectionKey } from "../injection.js";
import { activeAgentPicker } from "../store/pjPanel.js";

const AGENT_KINDS = [
  { id: "claude", label: "Claude Code" },
  { id: "codex", label: "Codex" },
  { id: "muse", label: "Muse Code" },
  { id: "agy", label: "Antigravity CLI" },
  { id: "copilot", label: "GitHub Copilot CLI" },
  { id: "grok", label: "Grok" },
  { id: "cursor", label: "Cursor" },
] as const;

const conn = inject(ConnectionKey, null);
const dialogEl = ref<HTMLDialogElement | null>(null);
const kind = ref("");
const model = ref("");
const effort = ref("");
const loading = ref(false);
const rows = ref<AssistantModelCatalog["models"]>([]);
const catalogSource = ref<AssistantModelCatalog["source"]>(undefined);
const catalogMessage = ref("");
let epoch = 0;

const modelOptions = computed(() => {
  const options = [{ id: "", label: "エージェントの既定値" }, ...rows.value];
  if (model.value && !options.some((r) => r.id === model.value)) {
    options.push({ id: model.value, label: `現在値：${model.value}` });
  }
  return options;
});

const effortOptions = computed(() => {
  const selected = rows.value.find((r) => r.id === model.value);
  const tiers = selected?.efforts ?? [];
  const options = [
    { id: "", label: "エージェントの既定値" },
    ...tiers.filter(Boolean).map((id) => ({ id, label: id })),
  ];
  if (effort.value && !options.some((r) => r.id === effort.value)) {
    options.push({ id: effort.value, label: `現在値：${effort.value}` });
  }
  return options;
});

async function loadModels(force = false) {
  const own = ++epoch;
  if (!kind.value) {
    loading.value = false;
    rows.value = [];
    catalogSource.value = undefined;
    catalogMessage.value = "";
    return;
  }
  loading.value = true;
  rows.value = [];
  catalogSource.value = undefined;
  catalogMessage.value = "モデル候補を読み込んでいます...";
  try {
    if (!conn) throw new Error("no connection");
    const catalog = await conn.request("agent.model_options", {
      kind: kind.value as "claude" | "codex" | "muse" | "agy" | "copilot" | "grok" | "cursor",
      refresh: force,
    });
    if (own !== epoch) return;
    rows.value = catalog.models;
    catalogSource.value = catalog.source;
    const sourceLabel = catalog.source
      ? ({
          cli: "CLIの候補",
          "local-cache": "ローカルキャッシュ",
          reference: "参考候補",
          unavailable: "未取得",
        }[catalog.source] ?? catalog.source)
      : "";
    catalogMessage.value = [catalog.message, sourceLabel ? `取得元：${sourceLabel}` : ""]
      .filter(Boolean)
      .join(" ");
  } catch {
    if (own !== epoch) return;
    rows.value = [];
    catalogMessage.value = "モデル候補を取得できません。既定値を選べます。";
  } finally {
    if (own === epoch) loading.value = false;
  }
}

watch(
  () => activeAgentPicker.value,
  async (req) => {
    if (!req) {
      dialogEl.value?.close();
      return;
    }
    kind.value = req.kind || (req.allowUnset ? "" : "claude");
    model.value = req.model || "";
    effort.value = req.effort || "";
    await nextTick();
    if (dialogEl.value && !dialogEl.value.open) {
      dialogEl.value.showModal();
    }
    void loadModels(false);
  },
);

function onKindChange() {
  model.value = "";
  effort.value = "";
  void loadModels(false);
}

function onModelChange() {
  const selected = rows.value.find((r) => r.id === model.value);
  if (selected && effort.value && selected.efforts.length > 0 && !(selected.efforts as readonly string[]).includes(effort.value)) {
    effort.value = "";
  }
}

function confirm() {
  const req = activeAgentPicker.value;
  if (!req) return;
  if (!req.allowUnset && !kind.value) return;
  req.resolve({
    kind: kind.value,
    model: kind.value ? model.value : "",
    effort: kind.value ? effort.value : "",
  });
}

function cancel() {
  activeAgentPicker.value?.resolve(null);
}
</script>

<template>
  <dialog
    ref="dialogEl"
    class="agent-picker-dialog"
    :aria-label="activeAgentPicker?.title ?? 'エージェント選択'"
    @cancel.prevent="cancel"
  >
    <div v-if="activeAgentPicker" class="agent-picker-body">
      <header class="agent-picker-head">
        <h3>{{ activeAgentPicker.title }}</h3>
        <button type="button" class="agent-picker-close soda-button-plain" aria-label="閉じる" @click="cancel">
          ✕
        </button>
      </header>

      <div class="agent-picker-fields">
        <label class="agent-picker-field">
          <span>エージェント</span>
          <select v-model="kind" @change="onKindChange">
            <option v-if="activeAgentPicker.allowUnset" value="">未設定</option>
            <option v-for="k in AGENT_KINDS" :key="k.id" :value="k.id">{{ k.label }}</option>
          </select>
        </label>

        <label class="agent-picker-field">
          <span>モデル</span>
          <select v-model="model" :disabled="loading || !kind" @change="onModelChange">
            <option v-for="row in modelOptions" :key="row.id" :value="row.id">{{ row.label }}</option>
          </select>
        </label>

        <label class="agent-picker-field">
          <span>Effort</span>
          <select v-model="effort" :disabled="loading || !kind">
            <option v-for="row in effortOptions" :key="row.id" :value="row.id">{{ row.label }}</option>
          </select>
        </label>
      </div>

      <div class="agent-picker-meta">
        <span class="agent-picker-status">{{ catalogMessage }}</span>
        <button
          type="button"
          class="agent-picker-refresh"
          :disabled="loading || !kind"
          @click="loadModels(true)"
        >
          候補を再取得
        </button>
      </div>

      <footer class="agent-picker-foot">
        <button type="button" class="agent-picker-cancel" @click="cancel">キャンセル</button>
        <button
          type="button"
          class="agent-picker-confirm"
          :disabled="!activeAgentPicker.allowUnset && !kind"
          @click="confirm"
        >
          確定
        </button>
      </footer>
    </div>
  </dialog>
</template>

<style scoped>
.agent-picker-dialog {
  padding: 0;
  border: 1px solid var(--soda-border, #334155);
  border-radius: 12px;
  background: var(--soda-panel, #1e293b);
  color: var(--soda-fg, #e2e8f0);
  width: min(460px, 92vw);
  box-shadow: 0 20px 50px rgba(0, 0, 0, 0.45);
}
.agent-picker-dialog::backdrop {
  background: rgba(2, 6, 23, 0.6);
  backdrop-filter: blur(2px);
}
.agent-picker-body {
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding: 18px 20px;
}
.agent-picker-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.agent-picker-head h3 {
  margin: 0;
  font-size: 1rem;
  font-weight: 600;
}
.agent-picker-close {
  background: transparent;
  border: none;
  color: var(--soda-muted, #94a3b8);
  cursor: pointer;
  padding: 4px 8px;
  font-size: 0.95rem;
}
.agent-picker-fields {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.agent-picker-field {
  display: flex;
  flex-direction: column;
  gap: 5px;
  font-size: 0.85rem;
}
.agent-picker-field span {
  color: var(--soda-muted, #94a3b8);
  font-weight: 500;
}
.agent-picker-field select {
  padding: 8px 10px;
  border-radius: 8px;
  border: 1px solid var(--soda-border, #334155);
  background: var(--soda-bg, #0f172a);
  color: var(--soda-fg, #e2e8f0);
  font-size: 0.9rem;
}
.agent-picker-meta {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  min-height: 24px;
}
.agent-picker-status {
  font-size: 0.78rem;
  color: var(--soda-muted, #94a3b8);
}
.agent-picker-refresh {
  flex: none;
  padding: 4px 10px;
  font-size: 0.78rem;
  border-radius: 6px;
  border: 1px solid var(--soda-border, #334155);
  background: transparent;
  color: var(--soda-fg, #e2e8f0);
  cursor: pointer;
}
.agent-picker-foot {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  padding-top: 6px;
  border-top: 1px solid var(--soda-border, #334155);
}
.agent-picker-cancel,
.agent-picker-confirm {
  padding: 7px 16px;
  border-radius: 8px;
  font-size: 0.88rem;
  cursor: pointer;
}
.agent-picker-cancel {
  border: 1px solid var(--soda-border, #334155);
  background: transparent;
  color: var(--soda-fg, #e2e8f0);
}
.agent-picker-confirm {
  border: 1px solid var(--soda-accent, #3b82f6);
  background: var(--soda-accent, #3b82f6);
  color: #fff;
  font-weight: 600;
}
.agent-picker-confirm:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}
</style>
