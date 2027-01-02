import { computed, ref } from "vue";

export type PjViewMode = "terminal" | "files" | "git";
export type PjGitSubView = "git-diff" | "git-graph";
export type RightPanelTab = "captain" | "inbox" | "board";

const RIGHT_WIDTH_KEY = "soda.rightPanelWidth";
function loadRightPanelWidth(): number {
  try {
    const raw = Number(localStorage.getItem(RIGHT_WIDTH_KEY));
    if (Number.isFinite(raw) && raw >= 280 && raw <= 760) return Math.round(raw);
  } catch {
    // ignore storage errors
  }
  return 390;
}

export const pjViewMode = ref<PjViewMode>("terminal");
export const pjGitSubView = ref<PjGitSubView>("git-diff");
export const pjSplitView = ref<boolean>(false);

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
