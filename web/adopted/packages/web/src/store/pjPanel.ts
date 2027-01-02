import { ref } from "vue";

export type PjViewMode = "terminal" | "files" | "git";
export type PjGitSubView = "git-diff" | "git-graph";

export const pjViewMode = ref<PjViewMode>("terminal");
export const pjGitSubView = ref<PjGitSubView>("git-diff");
export const pjSplitView = ref<boolean>(false);
export const inboxDrawerOpen = ref<boolean>(false);
export const captainDrawerOpen = ref<boolean>(false);

export function setPjViewMode(mode: PjViewMode): void {
  pjViewMode.value = mode;
}

export function togglePjSplitView(): void {
  pjSplitView.value = !pjSplitView.value;
}

export function toggleInboxDrawer(): void {
  const next = !inboxDrawerOpen.value;
  inboxDrawerOpen.value = next;
  if (next) captainDrawerOpen.value = false;
}

export function closeInboxDrawer(): void {
  inboxDrawerOpen.value = false;
}

export function toggleCaptainDrawer(): void {
  const next = !captainDrawerOpen.value;
  captainDrawerOpen.value = next;
  if (next) inboxDrawerOpen.value = false;
}

export function closeCaptainDrawer(): void {
  captainDrawerOpen.value = false;
}

export function closeAllDrawers(): void {
  inboxDrawerOpen.value = false;
  captainDrawerOpen.value = false;
}
