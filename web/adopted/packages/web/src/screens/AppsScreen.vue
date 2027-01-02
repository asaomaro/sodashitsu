<script setup lang="ts">
import { computed, inject, ref, watch } from "vue";
import { VIEWER_LABELS, type ViewerTab } from "@sodashitsu/protocol";
import { useViewerTabsStore } from "../store/viewerTabs.js";
import { useMachinesStore } from "../store/machines.js";
import { useViewStore } from "../store/view.js";
import { NativeCdpKey, NativeDesktopKey } from "../injection.js";
import ViewerTabView from "../components/ViewerTabView.vue";

const viewers = useViewerTabsStore();
const machines = useMachinesStore();
const view = useViewStore();
const desktop = inject(NativeDesktopKey, undefined);
const cdp = inject(NativeCdpKey, undefined);

const selectedMachineId = ref<string>(machines.selectedId);
const activeTabId = ref<string | null>(null);
const launching = ref(false);

watch(
  () => machines.selectedId,
  (id) => {
    if (id) selectedMachineId.value = id;
  },
);

const machineOptions = computed(() =>
  machines.sections.map((m) => ({
    id: m.id,
    label: m.label || m.id,
  })),
);

function machineLabelOf(machineId: string): string {
  return machines.sections.find((m) => m.id === machineId)?.label ?? machineId;
}

const openTabs = computed(() => [...viewers.tabs].reverse());
const activeTab = computed(() => openTabs.value.find((t) => t.id === activeTabId.value) ?? null);

watch(
  openTabs,
  (list) => {
    if (activeTabId.value && !list.some((t) => t.id === activeTabId.value)) {
      activeTabId.value = list[0]?.id ?? null;
    }
  },
  { immediate: true },
);

function supported(kind: ViewerTab["kind"]): boolean {
  void desktop?.stamp.value;
  void cdp?.stamp.value;
  const m = selectedMachineId.value;
  if (kind === "web-preview") return true;
  if (kind === "desktop") return desktop?.available(m) === true;
  if (kind === "vscode") return cdp?.available(m) === true;
  return false;
}

interface BuiltinAppCard {
  kind: ViewerTab["kind"];
  title: string;
  desc: string;
  badge: string;
}

const BUILTIN_APPS: BuiltinAppCard[] = [
  {
    kind: "desktop",
    title: VIEWER_LABELS.desktop ?? "リモートデスクトップ",
    desc: "接続先 PC やホストのデスクトップ画面を表示・操作し、ファイル送受信を行います。",
    badge: "画面共有",
  },
  {
    kind: "vscode",
    title: VIEWER_LABELS.vscode ?? "VS Code 共有",
    desc: "接続先マシンの VS Code ウィンドウを操舵室内から直接操作します。",
    badge: "エディタ",
  },
  {
    kind: "web-preview",
    title: VIEWER_LABELS["web-preview"] ?? "Web プレビュー",
    desc: "ローカル・リモートの Web アプリや開発サーバーの画面をブラウザ内で確認します。",
    badge: "プレビュー",
  },
];

async function launch(kind: ViewerTab["kind"]): Promise<void> {
  if (launching.value || !viewers.available || !supported(kind)) return;
  launching.value = true;
  try {
    const tab = await viewers.create({
      kind,
      label: VIEWER_LABELS[kind],
      workspaceId: view.workspaceId ?? "global",
      machineId: selectedMachineId.value,
    });
    activeTabId.value = tab.id;
  } catch {
    view.toast("アプリを開けませんでした。接続状態とサーバーの対応状況を確認してください。");
  } finally {
    launching.value = false;
  }
}

async function closeTab(id: string): Promise<void> {
  try {
    await viewers.remove(id);
    if (activeTabId.value === id) {
      activeTabId.value = openTabs.value.find((t) => t.id !== id)?.id ?? null;
    }
  } catch {
    view.toast("アプリタブを閉じられませんでした");
  }
}

function goConnections(): void {
  view.setScreen("connections");
}
</script>

<template>
  <section class="apps-screen" data-apps-screen aria-label="独立アプリ">
    <header class="apps-head">
      <div class="apps-head-left">
        <h2>アプリ</h2>
        <div class="apps-tabs" role="tablist" aria-label="開いているアプリ">
          <button
            type="button"
            class="app-tab"
            :class="{ active: activeTab === null }"
            role="tab"
            :aria-selected="activeTab === null"
            @click="activeTabId = null"
          >
            ランチャー
          </button>
          <div
            v-for="tab in openTabs"
            :key="tab.id"
            class="app-tab-pill"
            :class="{ active: activeTab?.id === tab.id }"
          >
            <button
              type="button"
              class="app-tab-main"
              role="tab"
              :aria-selected="activeTab?.id === tab.id"
              @click="activeTabId = tab.id"
            >
              <span>{{ tab.label }}</span>
              <small>{{ machineLabelOf(tab.machineId) }}</small>
            </button>
            <button
              type="button"
              class="app-tab-close"
              :aria-label="`${tab.label}を閉じる`"
              @click.stop="closeTab(tab.id)"
            >
              ×
            </button>
          </div>
        </div>
      </div>

      <div class="apps-head-right">
        <label v-if="machineOptions.length > 1" class="machine-picker">
          <span>接続先</span>
          <select v-model="selectedMachineId" aria-label="アプリを開くマシン">
            <option v-for="m in machineOptions" :key="m.id" :value="m.id">{{ m.label }}</option>
          </select>
        </label>
        <button type="button" class="apps-link-btn" @click="goConnections">外部接続を管理</button>
      </div>
    </header>

    <div class="apps-stage">
      <!-- Active standalone viewer tabs (keep web-preview alive while hidden) -->
      <ViewerTabView
        v-for="tab in openTabs.filter((t) => t.kind === 'web-preview' || t.id === activeTab?.id)"
        :key="tab.id"
        :tab="tab"
        standalone
        :active="activeTab?.id === tab.id"
        class="apps-viewer-layer"
        :style="{ display: activeTab?.id === tab.id ? 'flex' : 'none' }"
      />

      <!-- Launcher view when no app tab is selected -->
      <div v-if="!activeTab" class="apps-launcher">
        <div class="launcher-intro">
          <h3>PJ に依存しない独立アプリ</h3>
          <p>
            リモートデスクトップ・VS Code 共有・Web プレビューなど、特定の PJ に紐づかない独立ツールをここから開けます。
            <br />
            ※ yukkuri-studio や aidev など PJ 専属のアプリは、左サイドバーの各 PJ カード内「＋ アプリ追加」から追加してください。
          </p>
        </div>

        <div class="app-card-grid">
          <article
            v-for="card in BUILTIN_APPS"
            :key="card.kind"
            class="app-card"
            :class="{ disabled: !viewers.available || !supported(card.kind) }"
            :data-app-card="card.kind"
          >
            <div class="app-card-top">
              <div class="app-card-icon" aria-hidden="true">
                <svg v-if="card.kind === 'desktop'" viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
                  <rect x="2.5" y="4" width="19" height="13" rx="2" />
                  <path d="M8 21h8M12 17v4" />
                </svg>
                <svg v-else-if="card.kind === 'vscode'" viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
                  <path d="m16 18 6-6-6-6M8 6l-6 6 6 6" />
                </svg>
                <svg v-else viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
                  <rect x="3" y="4" width="18" height="16" rx="2" />
                  <path d="M3 9h18M7 6.5h.01M10 6.5h.01" />
                </svg>
              </div>
              <span class="app-badge">{{ card.badge }}</span>
            </div>
            <h4>{{ card.title }}</h4>
            <p class="app-card-desc">{{ card.desc }}</p>
            <div class="app-card-foot">
              <span class="app-status" :class="{ ok: viewers.available && supported(card.kind) }">
                {{
                  !viewers.available
                    ? "共有設定へ接続中…"
                    : supported(card.kind)
                      ? "利用可能"
                      : "このマシンでは未接続"
                }}
              </span>
              <button
                type="button"
                class="launch-btn"
                :disabled="launching || !viewers.available || !supported(card.kind)"
                @click="launch(card.kind)"
              >
                開く
              </button>
            </div>
          </article>
        </div>
      </div>
    </div>
  </section>
</template>

<style scoped>
.apps-screen {
  height: 100%;
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  background: var(--soda-bg, #1e1f29);
  color: var(--soda-fg, #f8f8f2);
}
.apps-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 18px;
  border-bottom: 1px solid var(--soda-menu-border, #44475a);
  background: color-mix(in srgb, var(--soda-menu-bg, #282a36) 55%, var(--soda-bg, #1e1f29));
  flex: none;
  flex-wrap: wrap;
}
.apps-head-left {
  display: flex;
  align-items: center;
  gap: 14px;
  min-width: 0;
  flex: 1;
  flex-wrap: wrap;
}
.apps-head h2 {
  margin: 0;
  font-size: 15px;
  white-space: nowrap;
}
.apps-tabs {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}
.app-tab,
.app-tab-pill {
  display: inline-flex;
  align-items: center;
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 8px;
  background: var(--soda-bg, #1e1f29);
  color: inherit;
  font-size: 12px;
}
.app-tab {
  padding: 5px 11px;
  cursor: pointer;
  font: inherit;
  font-size: 12px;
}
.app-tab.active,
.app-tab-pill.active {
  border-color: var(--soda-accent, #62d8bd);
  background: color-mix(in srgb, var(--soda-accent, #62d8bd) 16%, var(--soda-bg, #1e1f29));
  font-weight: 600;
}
.app-tab-main {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 5px 8px 5px 10px;
  border: 0;
  background: transparent;
  color: inherit;
  font: inherit;
  cursor: pointer;
}
.app-tab-main small {
  font-size: 10.5px;
  opacity: 0.7;
  font-weight: 400;
}
.app-tab-close {
  border: 0;
  background: transparent;
  color: inherit;
  opacity: 0.65;
  padding: 4px 8px 4px 4px;
  cursor: pointer;
  font: inherit;
}
.app-tab-close:hover {
  opacity: 1;
}
.apps-head-right {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-shrink: 0;
}
.machine-picker {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
}
.machine-picker select {
  font: inherit;
  font-size: 12px;
  color: inherit;
  background: var(--soda-bg, #1e1f29);
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 7px;
  padding: 4px 8px;
}
.apps-link-btn {
  font: inherit;
  font-size: 12px;
  color: inherit;
  background: var(--soda-bg, #1e1f29);
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 7px;
  padding: 5px 10px;
  cursor: pointer;
  white-space: nowrap;
}
.apps-link-btn:hover {
  background: var(--soda-menu-hover-bg, #343746);
}
.apps-stage {
  flex: 1;
  min-height: 0;
  min-width: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}
.apps-viewer-layer {
  flex: 1;
  min-height: 0;
  min-width: 0;
}
.apps-launcher {
  flex: 1;
  overflow-y: auto;
  padding: 24px 28px;
  max-width: 1080px;
  width: 100%;
  box-sizing: border-box;
}
.launcher-intro {
  margin-bottom: 20px;
}
.launcher-intro h3 {
  margin: 0 0 6px;
  font-size: 16px;
}
.launcher-intro p {
  margin: 0;
  font-size: 12.5px;
  line-height: 1.6;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 72%, transparent);
}
.app-card-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(270px, 1fr));
  gap: 14px;
}
.app-card {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 16px 18px;
  border-radius: 12px;
  border: 1px solid var(--soda-menu-border, #44475a);
  background: var(--soda-menu-bg, #282a36);
  transition: border-color 0.14s ease, transform 0.14s ease;
}
.app-card:not(.disabled):hover {
  border-color: color-mix(in srgb, var(--soda-accent, #62d8bd) 60%, var(--soda-menu-border));
}
.app-card.disabled {
  opacity: 0.72;
}
.app-card-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
}
.app-card-icon {
  width: 38px;
  height: 38px;
  border-radius: 10px;
  display: grid;
  place-items: center;
  background: color-mix(in srgb, var(--soda-accent, #62d8bd) 15%, var(--soda-bg, #1e1f29));
  color: var(--soda-accent, #62d8bd);
}
.app-badge {
  font-size: 11px;
  padding: 2px 8px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--soda-fg, #f8f8f2) 10%, transparent);
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 80%, transparent);
}
.app-card h4 {
  margin: 0;
  font-size: 14.5px;
}
.app-card-desc {
  margin: 0;
  font-size: 12px;
  line-height: 1.55;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 72%, transparent);
  flex: 1;
}
.app-card-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding-top: 8px;
  border-top: 1px solid color-mix(in srgb, var(--soda-menu-border, #44475a) 65%, transparent);
}
.app-status {
  font-size: 11.5px;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 60%, transparent);
}
.app-status.ok {
  color: var(--soda-accent, #62d8bd);
}
.launch-btn {
  font: inherit;
  font-size: 12px;
  font-weight: 600;
  color: inherit;
  background: color-mix(in srgb, var(--soda-accent, #62d8bd) 20%, var(--soda-bg, #1e1f29));
  border: 1px solid var(--soda-accent, #62d8bd);
  border-radius: 7px;
  padding: 5px 14px;
  cursor: pointer;
}
.launch-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
  border-color: var(--soda-menu-border, #44475a);
  background: var(--soda-bg, #1e1f29);
}
</style>
