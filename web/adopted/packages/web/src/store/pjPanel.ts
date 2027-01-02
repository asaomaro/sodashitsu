import { computed, ref } from "vue";

export type PjViewMode = "terminal" | "files" | "git";
export type PjGitSubView = "git-diff" | "git-graph";
export type RightPanelTab = "captain" | "inbox" | "board";
export type AppLayoutMode = "app" | "split" | "terminal";

const RIGHT_WIDTH_KEY = "soda.rightPanelWidth";
const APP_SPLIT_KEY = "soda.appSplitRatio";
function loadRightPanelWidth(): number {
  try {
    const raw = Number(localStorage.getItem(RIGHT_WIDTH_KEY));
    if (Number.isFinite(raw) && raw >= 280 && raw <= 760) return Math.round(raw);
  } catch {
    // ignore storage errors
  }
  return 390;
}
function loadAppSplitRatio(): number {
  try {
    const raw = Number(localStorage.getItem(APP_SPLIT_KEY));
    if (Number.isFinite(raw) && raw >= 25 && raw <= 75) return Math.round(raw);
  } catch {
    // ignore storage errors
  }
  return 58;
}

export const pjViewMode = ref<PjViewMode>("terminal");
export const pjGitSubView = ref<PjGitSubView>("git-diff");
export const pjSplitView = ref<boolean>(false);
export const pjOpenFileRequest = ref<{ seq: number; path: string } | null>(null);
let pjOpenFileSeq = 0;

export function requestPjOpenFile(path: string): void {
  const clean = path.trim().replace(/^\/+/, "");
  if (!clean) return;
  pjOpenFileRequest.value = { seq: ++pjOpenFileSeq, path: clean };
}

export const appLayoutMode = ref<AppLayoutMode>("app");
export const appSplitRatio = ref<number>(loadAppSplitRatio());
export const appFocusedWorkerId = ref<string | null>(null);

export interface AppTerminalBarItem {
  paneId: string;
  label: string;
  role?: string;
}

export interface AppOpenTerminalRequest {
  seq: number;
  displayPaneId: string;
  paneId: string | null;
  mode: AppLayoutMode;
}

export const appTerminalBarOverrides = ref<Record<string, AppTerminalBarItem[]>>({});
export const appOpenTerminalRequest = ref<AppOpenTerminalRequest | null>(null);
let openTerminalSeq = 0;

export function setAppTerminalBar(
  displayPaneId: string,
  items: AppTerminalBarItem[] | null,
): void {
  const next = { ...appTerminalBarOverrides.value };
  if (!items || items.length === 0) {
    delete next[displayPaneId];
  } else {
    next[displayPaneId] = items;
  }
  appTerminalBarOverrides.value = next;
}

export function requestAppOpenTerminal(
  displayPaneId: string,
  paneId: string | null,
  mode: AppLayoutMode,
): void {
  appOpenTerminalRequest.value = {
    seq: ++openTerminalSeq,
    displayPaneId,
    paneId,
    mode,
  };
}

export interface AgentPickerSelection {
  kind: string;
  model: string;
  effort: string;
}

export interface ActiveAgentPicker {
  title: string;
  kind: string;
  model: string;
  effort: string;
  allowUnset: boolean;
  resolve: (selection: AgentPickerSelection | null) => void;
}

export const activeAgentPicker = ref<ActiveAgentPicker | null>(null);

export function openAgentPicker(opts: {
  title?: string;
  kind?: string;
  model?: string;
  effort?: string;
  allowUnset?: boolean;
}): Promise<AgentPickerSelection | null> {
  if (activeAgentPicker.value) {
    activeAgentPicker.value.resolve(null);
    activeAgentPicker.value = null;
  }
  return new Promise((resolve) => {
    activeAgentPicker.value = {
      title: opts.title?.trim() || "エージェント・モデルを選択",
      kind: opts.kind ?? "",
      model: opts.model ?? "",
      effort: opts.effort ?? "",
      allowUnset: opts.allowUnset === true,
      resolve: (selection) => {
        activeAgentPicker.value = null;
        resolve(selection);
      },
    };
  });
}

export function setAppLayoutMode(mode: AppLayoutMode): void {
  appLayoutMode.value = mode;
}

export function setAppSplitRatio(pct: number): void {
  const clamped = Math.max(25, Math.min(75, Math.round(pct)));
  appSplitRatio.value = clamped;
  try {
    localStorage.setItem(APP_SPLIT_KEY, String(clamped));
  } catch {
    // ignore storage errors
  }
}

export function focusAppWorker(paneId: string | null): void {
  appFocusedWorkerId.value = paneId;
}

export const rightPanelTab = ref<RightPanelTab | null>(null);
export const lastRightPanelTab = ref<RightPanelTab>("captain");
export const rightPanelWidth = ref<number>(loadRightPanelWidth());

export const inboxDrawerOpen = computed(() => rightPanelTab.value === "inbox");
export const captainDrawerOpen = computed(() => rightPanelTab.value === "captain");
export const boardDrawerOpen = computed(() => rightPanelTab.value === "board");

export function setPjViewMode(mode: PjViewMode): void {
  pjViewMode.value = mode;
}

export function togglePjSplitView(): void {
  pjSplitView.value = !pjSplitView.value;
}

export function setRightPanelWidth(px: number): void {
  const clamped = Math.max(280, Math.min(760, Math.round(px)));
  rightPanelWidth.value = clamped;
  try {
    localStorage.setItem(RIGHT_WIDTH_KEY, String(clamped));
  } catch {
    // ignore storage errors
  }
}

export function openRightPanel(tab: RightPanelTab): void {
  lastRightPanelTab.value = tab;
  rightPanelTab.value = tab;
}

export function toggleRightPanel(tab?: RightPanelTab): void {
  if (!tab) {
    if (rightPanelTab.value) {
      rightPanelTab.value = null;
    } else {
      rightPanelTab.value = lastRightPanelTab.value;
    }
    return;
  }
  if (rightPanelTab.value === tab) {
    rightPanelTab.value = null;
  } else {
    lastRightPanelTab.value = tab;
    rightPanelTab.value = tab;
  }
}

export function toggleInboxDrawer(): void {
  toggleRightPanel("inbox");
}

export function closeInboxDrawer(): void {
  if (rightPanelTab.value === "inbox") rightPanelTab.value = null;
}

export function toggleCaptainDrawer(): void {
  toggleRightPanel("captain");
}

export function closeCaptainDrawer(): void {
  if (rightPanelTab.value === "captain") rightPanelTab.value = null;
}

export function toggleBoardDrawer(): void {
  toggleRightPanel("board");
}

export function closeAllDrawers(): void {
  rightPanelTab.value = null;
}
