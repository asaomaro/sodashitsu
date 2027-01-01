import { loadSystemFooterSettings, type SystemFooterSettings } from "@sodashitsu/protocol";
import { loadStatuslineSettings, type StatuslineSettings } from "@sodashitsu/protocol";
import {
  loadAgentHeaderActions,
  loadAgentActionSettings,
  type AgentActionSettings,
  loadSummarySettings,
  SummarySettingsSchema,
  type AgentHeaderAction,
  type SummarySettings,
} from "@sodashitsu/protocol";
import type { DisplayDock, DisplayEdge, ThemeName } from "@sodashitsu/protocol";
import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { nextThemeModePatch, commandKeyDefs, type KeyTargetId } from "@sodashitsu/client-core";
import { useCommandsStore } from "./commands.js";
import {
  emptyKeyPrefs,
  loadKeyPrefs,
  serializeKeyPrefs,
  withBindings,
  withNavigateBinding,
  withoutBindings,
  withoutNavigateBinding,
  withPrefix,
  type KeyPrefs,
} from "@sodashitsu/client-core";
import { resolveKeymap, type ResolvedKeymap } from "@sodashitsu/client-core";
import type { NavigateKeyId } from "@sodashitsu/client-core";
import { resolveNavigateKeymap, type ResolvedNavigateKeymap } from "@sodashitsu/client-core";
import { loadButtonTheme, loadThemePrefs, resolveTheme } from "@sodashitsu/client-core";
import {
  emptyThemeOverrides,
  loadThemeOverrides,
  serializeThemeOverrides,
  withOverride,
  withoutOverride,
  type ThemeOverrideBucket,
  type ThemeOverrides,
} from "../theme/themeOverrides.js";
import type { CssVar } from "@sodashitsu/client-core";
import { loadScrollbackPref, type ScrollbackPref } from "../term/scrollback.js";
import {
  loadTabBarAlways,
  loadTabBarPosition,
  loadTabBarRightEntries,
  loadTabBarRightSeparator,
  MAX_TAB_BAR_RIGHT_ENTRIES,
  type TabBarPosition,
  type TabBarRightEntry,
} from "@sodashitsu/client-core";
import {
  effectiveLayout,
  loadSidebarRows,
  serializeSidebarRows,
  type RowLayout,
  type SidebarArea,
  type SidebarRowsPrefs,
} from "@sodashitsu/client-core";
import {
  buildNewCwd,
  loadNewCwdPath,
  loadNewCwdPolicy,
  loadPaneAgentNameVisible,
  loadPaneBorders,
  loadPaneGaps,
  loadDisplayBandEdge,
  loadDisplayPanelDock,
  loadDisplayPanelInitial,
  loadDisplayScriptEnabled,
  loadShellCwdTracking,
  loadStatusSymbols,
  loadUiStyle,
  type DisplayPanelInitial,
  type NewCwdPolicy,
  type PaneBorders,
  type UiStyle,
} from "@sodashitsu/client-core";
import { readPrefs, writePrefs } from "./view.js";
import { loadFileLocality, type FileLocality } from "../term/FileTransfer.js";

// 共有の設定の読み込みは client-core（web と端末版が同じ規則で読む。統合の review）。今までの import 先を保つため再び出す。
export {
  buildNewCwd,
  loadNewCwdPath,
  loadNewCwdPolicy,
  loadPaneAgentNameVisible,
  loadPaneBorders,
  loadPaneGaps,
  loadDisplayBandEdge,
  loadDisplayPanelDock,
  loadDisplayPanelInitial,
  loadDisplayScriptEnabled,
  loadShellCwdTracking,
  loadStatusSymbols,
  loadTabBarAlways,
  loadUiStyle,
  type NewCwdPolicy,
};

/**
 * 設定ダイアログの「表示」と「端末」の節の値（20260921-herdr-settings-gaps）。
 * 通知の節の値は `store/notifications.ts`、サイドバーの幅と折りたたみは `store/view.ts`（設定の項目ではなく
 * 操作した結果を覚えるだけ。D1）。**どれも `soda.prefs.v1` の読み書きは `readPrefs`/`writePrefs` に任せる**
 * （所有者を 1 つにする。`view.ts` の注記）。
 */

/**
 * 全画面のときブラウザ予約キーも Keyboard Lock で受け取るか（20260922-keybinding-usability。
 * design「US4」）。**既定は無効**——実験的 API・Chromium 系限定のため（AC11）。
 */
export function loadKeyboardLockInFullscreen(raw: unknown): boolean {
  return typeof raw === "boolean" ? raw : false;
}

/**
 * pane の枠・隙間の太さ（20260922-appearance-settings-rest）。既定は今までと同じ見た目
 * （`"default"`＝4px 相当）。値そのもの（px 数）は `PaneFrame.vue`/`Splitter.vue` が読む
 * CSS 変数 `--soda-pane-gap` へ配る側（`App.vue`）が持つ。
 */
export type PaneFrameThickness = "thin" | "default" | "thick";
export const PANE_FRAME_THICKNESS_PX: Record<PaneFrameThickness, number> = {
  thin: 2,
  default: 4,
  thick: 6,
};
/**
 * 様式ごとの、pane の枠・隙間の太さの表（20261008-ui-style の D7）。**クラシックは今の値のまま**（上の `PANE_FRAME_THICKNESS_PX`）。モダンの値は仮置き
 * （利用者が、絵を見て決める。**数値を変えるのは、ここだけ**）。配る所は `App.vue` の 1 か所（`--soda-pane-gap`）。
 */
export const PANE_FRAME_THICKNESS_PX_BY_STYLE: Record<
  UiStyle,
  Record<PaneFrameThickness, number>
> = {
  classic: PANE_FRAME_THICKNESS_PX,
  modern: { thin: 4, default: 8, thick: 12 },
};
/** いま当てる太さ（px）。 */
export function paneGapPxFor(style: UiStyle, thickness: PaneFrameThickness): number {
  return PANE_FRAME_THICKNESS_PX_BY_STYLE[style][thickness];
}
// `PANE_FRAME_THICKNESS_PX` から導く（許容値の一覧をここで別に持たない。増減しても1箇所で揃う）。
const PANE_FRAME_THICKNESSES = Object.keys(PANE_FRAME_THICKNESS_PX) as PaneFrameThickness[];

/** 保存された太さを読む。3つのどれかでなければ既定の `"default"`。 */
export function loadPaneFrameThickness(raw: unknown): PaneFrameThickness {
  return PANE_FRAME_THICKNESSES.includes(raw as PaneFrameThickness)
    ? (raw as PaneFrameThickness)
    : "default";
}

/**
 * pane 領域の外周の枠（20260922-tabbar-pane-appearance。herdr の `ui.pane_outer_borders` 相当。PR #12 から
 * 取り込み）。既定は今までと同じ見た目＝「無し」——外周の枠は本製品にこれまで無かった装飾なので、
 * `paneFrameThickness`（既存の各 pane 内側の枠）と違い「入れると変わる」opt-in にする。
 */
export function loadPaneOuterBorders(raw: unknown): boolean {
  return typeof raw === "boolean" ? raw : false;
}

export const useSettingsStore = defineStore("settings", () => {
  const initial = readPrefs();
  const agentActionSettings = ref(loadAgentActionSettings(initial["agentActionSettings"], initial["agentHeaderActions"]));
  function setAgentActionSettings(v: AgentActionSettings): void {
    agentActionSettings.value = loadAgentActionSettings(v);
    writePrefs({ agentActionSettings: agentActionSettings.value });
  }
  const agentHeaderActions = ref(loadAgentHeaderActions(initial["agentHeaderActions"]));
  const systemFooterSettings = ref(loadSystemFooterSettings(initial["systemFooterSettings"]));
  function setSystemFooterSettings(v: SystemFooterSettings) {
    systemFooterSettings.value = loadSystemFooterSettings(v);
    writePrefs({ systemFooterSettings: systemFooterSettings.value });
  }
  const statuslineSettings = ref(loadStatuslineSettings(initial["statuslineSettings"]));
  function setStatuslineSettings(v: StatuslineSettings) {
    statuslineSettings.value = loadStatuslineSettings(v);
    writePrefs({ statuslineSettings: statuslineSettings.value });
  }
  const summarySettings = ref<SummarySettings>({ ...loadSummarySettings(undefined), autoUpdate: false });
  const summaryConfigured=ref(false);
  let summaryWriter: ((value: SummarySettings | null) => void) | undefined;
  function bindSummaryWriter(writer: (value: SummarySettings | null) => void) { summaryWriter = writer; }
  function applySummarySettings(value: SummarySettings | null) {
    summarySettings.value = { ...loadSummarySettings(value ?? undefined), autoUpdate: value?.autoUpdate === true };
    summaryConfigured.value = value !== null;
  }
  function setAgentHeaderActions(v: AgentHeaderAction[]): void {
    agentHeaderActions.value = loadAgentHeaderActions(v);
    writePrefs({ agentHeaderActions: agentHeaderActions.value });
  }
  function setSummarySettings(v: SummarySettings): void {
    const before = summarySettings.value, wasConfigured = summaryConfigured.value;
    summarySettings.value = loadSummarySettings(v);
    summaryConfigured.value=SummarySettingsSchema.safeParse(v).success;
    if (!wasConfigured || before.kind !== v.kind || before.model !== v.model || before.effort !== v.effort || before.notificationSummary !== v.notificationSummary || (before.autoUpdate === true) !== (v.autoUpdate === true)) summaryWriter?.(summarySettings.value);
  }
  function clearSummarySettings(){summarySettings.value={...loadSummarySettings(undefined),autoUpdate:false};summaryConfigured.value=false;summaryWriter?.(null);}

  /** 状態を色に加えて記号でも示すか（`StateIcon.vue` が読む）。 */
  const statusSymbols = ref(loadStatusSymbols(initial["statusSymbols"]));
  /** 全画面のときブラウザ予約キーも Keyboard Lock で受け取るか（`KeyboardLockController` が読む）。 */
  const keyboardLockInFullscreen = ref(
    loadKeyboardLockInFullscreen(initial["keyboardLockInFullscreen"]),
  );
  /** pane の枠・隙間の太さ（`App.vue` が CSS 変数へ配る）。 */
  const paneFrameThickness = ref(loadPaneFrameThickness(initial["paneFrameThickness"]));
  /** pane にエージェント名を可視で出すか（`PaneFrame.vue` が読む）。 */
  const viewTitleVisible = ref(initial["viewTitleVisible"] !== false);
  const workViewButtonVisible = ref(initial["workViewButtonVisible"] !== false);
  const connectionViewButtonVisible = ref(initial["connectionViewButtonVisible"] !== false);
  function setWorkViewButtonVisible(v: boolean): void {
    workViewButtonVisible.value = v;
    writePrefs({ workViewButtonVisible: v });
  }
  function setConnectionViewButtonVisible(v: boolean): void {
    connectionViewButtonVisible.value = v;
    writePrefs({ connectionViewButtonVisible: v });
  }
  const paneAgentNameVisible = ref(loadPaneAgentNameVisible(initial["paneAgentNameVisible"]));
  /**
   * tab バーの位置・右端のエントリ・pane 領域の外周の枠（20260922-tabbar-pane-appearance。herdr の
   * `ui.tab_bar_position`/`ui.tab_bar_right`/`ui.pane_outer_borders` 相当。PR #12 から取り込み。
   * `paneFrameThickness`/`paneAgentNameVisible`〔20260922-appearance-settings-rest〕とは別の設定で、
   * 両立する——前者は各 pane の内側の枠・後者は pane 領域全体の外周）。
   */
  const tabBarPosition = ref<TabBarPosition>(loadTabBarPosition(initial["tabBarPosition"]));
  /**
   * tab が 1 つのときも tab バーを出すか（20261008-ui-style の AC24）。`null`＝様式に従う（クラシック: 出さない・モダン: 出す）。
   * 利用者が選んだ `true`・`false` は、様式を切り替えても残る。共有の設定。端末版は読まない。
   */
  const tabBarAlways = ref<boolean | null>(loadTabBarAlways(initial["tabBarAlways"]));
  const tabBarRight = ref<TabBarRightEntry[]>(loadTabBarRightEntries(initial["tabBarRight"]));
  const tabBarRightSeparator = ref(loadTabBarRightSeparator(initial["tabBarRightSeparator"]));
  const paneOuterBorders = ref(loadPaneOuterBorders(initial["paneOuterBorders"]));
  /** pane の枠の描画モード・隙間（`PaneFrame.vue` が読む。20260926-pane-frame-auto-mode）。 */
  const paneBorders = ref<PaneBorders>(loadPaneBorders(initial["paneBorders"]));
  const paneGaps = ref(loadPaneGaps(initial["paneGaps"]));
  /**
   * 画面の様式（20261008-ui-style。`classic`・`modern`）。`ThemeController` が `document.documentElement.dataset.uiStyle` へ当てる。
   * 共有の設定（`theme` と同じ道）。端末版は読まない。
   */
  const uiStyle = ref<UiStyle>(loadUiStyle(initial["uiStyle"]));
  /** このブラウザの scrollback の設定。使う行数は `term/scrollback.ts` の `effectiveScrollback` が決める。 */
  const scrollback = ref<ScrollbackPref>(loadScrollbackPref(initial["scrollback"]));
  /** このブラウザをサーバと同じマシンとして扱うか（端末のファイルのリンク・ドロップ。`FileTransfer` が読む）。ブラウザごと（サーバと共有しない）。 */
  const fileLocality = ref<FileLocality>(loadFileLocality(initial["fileLocality"]));
  /** 新しい workspace・tab・分割を開く場所の方針と、「指定した場所」のパス（方針が `path` のときだけ使う）。 */
  const newCwdPolicy = ref<NewCwdPolicy>(loadNewCwdPolicy(initial["newCwdPolicy"]));
  const newCwdPath = ref(loadNewCwdPath(initial["newCwdPath"]));
  /** workspace に PJ フォルダが設定されている場合、新規ペイン・タブのカレントディレクトリに PJ フォルダを優先する。 */
  const newCwdPreferProjectDir = ref(initial["newCwdPreferProjectDir"] === true);
  /** Windows で pane のシェルに場所の知らせを差し込むか（20260928-windows-pane-cwd。読むのはサーバ。次に開く pane から効く）。 */
  const shellCwdTracking = ref(loadShellCwdTracking(initial["shellCwdTracking"]));
  /**
   * スクリプトが動く表示（`script-html`）を許可するか（20261007-soda-extensions）。**既定は無効**。検査はサーバ（`DisplayService`）が本物で、ここは画面の側の二重の守り（無効なら枠を作らない）と、設定の画面の表示。
   * 共有の設定（`prefs.set`）で、サーバと全画面に配られる。
   */
  const displayScriptEnabled = ref<boolean | null>(null);
  /**
   * 表示の面の初めの状態・置き場所の既定（20261008-display-layout）。記憶の無い面にだけ効く（プログラムの指定の次）。共有の設定。
   * `displayPanelDock` の選択肢は PR-A の画面には出さない（値の読みと ref は入れておく）。
   */
  const displayPanelInitial = ref<DisplayPanelInitial>(
    loadDisplayPanelInitial(initial["displayPanelInitial"]),
  );
  const displayPanelDock = ref<DisplayDock>(loadDisplayPanelDock(initial["displayPanelDock"]));
  const displayBandEdge = ref<DisplayEdge>(loadDisplayBandEdge(initial["displayBandEdge"]));
  /**
   * テーマ（20260921-theme-settings）。1 つのテーマ・自動の切替・明るいとき・暗いとき（null＝まだ選んでいない＝1 つのテーマの対）。
   * 読み込みは値ごとに落とす（`loadThemePrefs`。AC4）。
   */
  const themePrefs = loadThemePrefs(initial);
  const theme = ref<ThemeName>(themePrefs.theme);
  const themeAuto = ref(themePrefs.auto);
  const buttonTheme=ref(loadButtonTheme(initial["buttonTheme"]));
  const themeLight = ref<ThemeName | null>(themePrefs.light);
  const themeDark = ref<ThemeName | null>(themePrefs.dark);
  /**
   * サイドバーの行の並び（20260927-sidebar-row-tokens。herdr の `[ui.sidebar.*].rows`）。区画ごとに null＝既定。読み込みは値ごとに落とす
   * （`sidebar/rowLayout.ts` の `loadSidebarRows`）。ブラウザごと（ほかの外観の設定と同じ）。
   */
  const sidebarRows = ref<SidebarRowsPrefs>(loadSidebarRows(initial["sidebarRows"]));
  /** 実際に使う並び（`Sidebar.vue` が読む）。 */
  const spacesLayout = computed<RowLayout>(() => effectiveLayout(sidebarRows.value, "spaces"));
  const agentsLayout = computed<RowLayout>(() => effectiveLayout(sidebarRows.value, "agents"));
  /** OS（ブラウザ）の明暗が暗いか。`ThemeController.start()` が `matchMedia` の値で上書きし、変化を追う（初期は暗い＝herdr の「分からなければ暗い」）。 */
  const systemDark = ref(true);
  /** いま使うテーマ（名前の解決は `theme/themes.ts` の `resolveTheme` の 1 か所）。 */
  const effectiveTheme = computed<ThemeName>(() =>
    resolveTheme(
      { theme: theme.value, auto: themeAuto.value, light: themeLight.value, dark: themeDark.value },
      systemDark.value,
    ),
  );

  /** 反映と保存を同時に行う（確定ボタンを置かない。AC-I2）。 */
  function setStatusSymbols(v: boolean): void {
    statusSymbols.value = v;
    writePrefs({ statusSymbols: v });
  }

  /** 反映と保存を同時に行う（20260922-keybinding-usability。AC11）。 */
  function setKeyboardLockInFullscreen(v: boolean): void {
    keyboardLockInFullscreen.value = v;
    writePrefs({ keyboardLockInFullscreen: v });
  }

  /** 反映と保存を同時に行う（確定ダイアログを挟まない。AC-I2）。 */
  function setPaneFrameThickness(v: PaneFrameThickness): void {
    paneFrameThickness.value = v;
    writePrefs({ paneFrameThickness: v });
  }

  /** 反映と保存を同時に行う（確定ダイアログを挟まない。AC-I2）。 */
  function setPaneAgentNameVisible(v: boolean): void {
    paneAgentNameVisible.value = v;
    writePrefs({ paneAgentNameVisible: v });
  }

  /** 反映と保存を同時に行う。`null`（既定＝様式に従う）も、いつも書く（消さない。「既定に戻す」の保存値）。 */
  function setTabBarAlways(v: boolean | null): void {
    const normalized = loadTabBarAlways(v);
    tabBarAlways.value = normalized;
    writePrefs({ tabBarAlways: normalized });
  }

  /** 反映と保存を同時に行う（PR #12 から取り込み）。 */
  function setTabBarPosition(v: TabBarPosition): void {
    tabBarPosition.value = v;
    writePrefs({ tabBarPosition: v });
  }

  /**
   * `tabBarRight` を丸ごと差し替える。`loadTabBarRightEntries` を通して正規化・上限の切り詰めをしてから、
   * 状態にも保存にも同じ内容が既にあれば何もしない（`replaceKeyPrefs` と同じ二重の比較。PR #12 から取り込み）。
   * `add`/`remove`/`move`/`update` の各操作からもこれを経由する。
   */
  function setTabBarRight(entries: readonly TabBarRightEntry[]): void {
    const normalized = loadTabBarRightEntries(entries);
    const serialized = JSON.stringify(normalized);
    const sameState = serialized === JSON.stringify(tabBarRight.value);
    const sameStored = serialized === JSON.stringify(readPrefs()["tabBarRight"] ?? []);
    if (sameState && sameStored) return;
    if (!sameState) tabBarRight.value = normalized;
    writePrefs({ tabBarRight: normalized });
  }

  /** 末尾に既定値のエントリを追加する（上限に達していたら何もしない）。 */
  function addTabBarRightEntry(kind: TabBarRightEntry["kind"]): void {
    if (tabBarRight.value.length >= MAX_TAB_BAR_RIGHT_ENTRIES) return;
    const entry: TabBarRightEntry =
      kind === "datetime"
        ? { kind, format: "time" }
        : kind === "text"
          ? { kind, text: "" }
          : { kind };
    setTabBarRight([...tabBarRight.value, entry]);
  }

  /** 指定した位置のエントリを消す。 */
  function removeTabBarRightEntry(index: number): void {
    setTabBarRight(tabBarRight.value.filter((_, i) => i !== index));
  }

  /** 指定した位置のエントリを 1 つ隣と入れ替える。端では何もしない。 */
  function moveTabBarRightEntry(index: number, direction: -1 | 1): void {
    const next = index + direction;
    if (
      index < 0 ||
      index >= tabBarRight.value.length ||
      next < 0 ||
      next >= tabBarRight.value.length
    )
      return;
    const reordered = [...tabBarRight.value];
    const moved = reordered[index]!;
    reordered[index] = reordered[next]!;
    reordered[next] = moved;
    setTabBarRight(reordered);
  }

  /** 指定した位置のエントリを差し替える（datetime の書式・text の文字列の変更）。 */
  function updateTabBarRightEntry(index: number, entry: TabBarRightEntry): void {
    if (index < 0 || index >= tabBarRight.value.length) return;
    const next = [...tabBarRight.value];
    next[index] = entry;
    setTabBarRight(next);
  }

  /** 反映と保存を同時に行う。 */
  function setTabBarRightSeparator(v: string): void {
    const normalized = loadTabBarRightSeparator(v);
    tabBarRightSeparator.value = normalized;
    writePrefs({ tabBarRightSeparator: normalized });
  }

  /** 反映と保存を同時に行う。 */
  function setPaneOuterBorders(v: boolean): void {
    paneOuterBorders.value = v;
    writePrefs({ paneOuterBorders: v });
  }

  /** 反映と保存を同時に行う。**値は、いつも書く**（`classic` のときも消さない。「既定へ戻す」の入口は作らない）。 */
  function setUiStyle(v: UiStyle): void {
    const normalized = loadUiStyle(v);
    uiStyle.value = normalized;
    writePrefs({ uiStyle: normalized });
  }

  /** 反映と保存を同時に行う。 */
  function setViewTitleVisible(v: boolean): void {
    viewTitleVisible.value = v;
    writePrefs({ viewTitleVisible: v });
  }

  function setPaneBorders(v: PaneBorders): void {
    paneBorders.value = v;
    writePrefs({ paneBorders: v });
  }

  /** 反映と保存を同時に行う。 */
  function setPaneGaps(v: boolean): void {
    paneGaps.value = v;
    writePrefs({ paneGaps: v });
  }

  /** 反映と保存を同時に行う。**効くのはその後に作る端末から**（既に開いている pane は変えない。AC9）。 */
  function setScrollback(v: ScrollbackPref): void {
    scrollback.value = v;
    writePrefs({ scrollback: v });
  }

  /** 反映と保存を同時に行う（次のクリック・ドロップから効く）。 */
  function setFileLocality(v: FileLocality): void {
    fileLocality.value = v;
    writePrefs({ fileLocality: v });
  }

  /** 反映と保存を同時に行う。**効くのは次に開く pane から**（既に開いている pane は変えない。20260928-windows-pane-cwd の AC6）。 */
  function setShellCwdTracking(v: boolean): void {
    shellCwdTracking.value = v;
    writePrefs({ shellCwdTracking: v });
  }

  /** 反映と保存を同時に行う。無効にすると、サーバが出ている `script-html` の面を全部閉じる。 */
  function setDisplayScriptEnabled(v: boolean | null): void {
    displayScriptEnabled.value = v;
  }

  function setDisplayPanelInitial(v: DisplayPanelInitial): void {
    displayPanelInitial.value = v;
    writePrefs({ displayPanelInitial: v });
  }
  function setDisplayPanelDock(v: DisplayDock): void {
    displayPanelDock.value = v;
    writePrefs({ displayPanelDock: v });
  }
  function setDisplayBandEdge(v: DisplayEdge): void {
    displayBandEdge.value = v;
    writePrefs({ displayBandEdge: v });
  }

  /** 反映と保存を同時に行う。**効くのは次に開く workspace・tab・分割から**（既に開いている pane は変えない。AC10）。 */
  function setNewCwdPolicy(v: NewCwdPolicy): void {
    newCwdPolicy.value = v;
    writePrefs({ newCwdPolicy: v });
  }

  /** 反映と保存を同時に行う。呼ぶのは入れ終えたとき（入力欄の `change`）だけ——打ちかけの値で開かない（AC-I2）。 */
  function setNewCwdPath(v: string): void {
    newCwdPath.value = v;
    writePrefs({ newCwdPath: v });
  }

  function setNewCwdPreferProjectDir(v: boolean): void {
    newCwdPreferProjectDir.value = v;
    writePrefs({ newCwdPreferProjectDir: v });
  }

  /**
   * 1 つのテーマを選ぶ。反映と保存を同時に行う。**自動の切替が入っていたら切る**（herdr の「設定画面で手で選ぶと auto_switch が切れる」。AC7）。
   */
  function setTheme(v: ThemeName): void {
    theme.value = v;
    themeAuto.value = false;
    writePrefs({ theme: v, themeAuto: false });
  }

  function cycleThemeMode():void {
    const patch=nextThemeModePatch({theme:theme.value,themeAuto:themeAuto.value,themeLight:themeLight.value,themeDark:themeDark.value});
    theme.value=patch.theme;themeAuto.value=patch.themeAuto;themeLight.value=patch.themeLight;themeDark.value=patch.themeDark;writePrefs(patch);
  }

  /** ボタンにテーマ色を当てる範囲。 */
  function setButtonTheme(v: import("@sodashitsu/protocol").ButtonThemeMode): void {
    buttonTheme.value = loadButtonTheme(v);
    writePrefs({ buttonTheme: buttonTheme.value });
  }

  /** 自動の切替の入切。切ると 1 つのテーマに戻る（`resolveTheme`。AC7）。 */
  function setThemeAuto(v: boolean): void {
    themeAuto.value = v;
    writePrefs({ themeAuto: v });
  }

  /** 明るいときのテーマ。null で既定（1 つのテーマの対）に戻り、また追従する（design D7）。 */
  function setThemeLight(v: ThemeName | null): void {
    themeLight.value = v;
    writePrefs({ themeLight: v });
  }

  /** 暗いときのテーマ。null で既定に戻る。 */
  function setThemeDark(v: ThemeName | null): void {
    themeDark.value = v;
    writePrefs({ themeDark: v });
  }

  /**
   * サイドバーの行の並びを丸ごと差し替えて保存する（`replaceKeyPrefs` と同じ形）。保存する形を読み直して正規化し（読めない値は反映せず捨てる）、
   * 状態も保存も同じなら何もしない。両方の区画が既定なら `sidebarRows` の項目ごと消す。
   */
  function replaceSidebarRows(next: SidebarRowsPrefs): void {
    const serialized = serializeSidebarRows(loadSidebarRows(serializeSidebarRows(next)));
    const normalized = loadSidebarRows(serialized);
    const json = JSON.stringify(serialized ?? null);
    const sameState = json === JSON.stringify(serializeSidebarRows(sidebarRows.value) ?? null);
    const sameStored = json === JSON.stringify(readPrefs()["sidebarRows"] ?? null);
    if (sameState && sameStored) return;
    if (!sameState) sidebarRows.value = normalized;
    writePrefs({ sidebarRows: serialized });
  }

  /** 1 つの区画の並びを差し替える（null で既定へ戻す。AC15）。設定画面はこれを使う。 */
  function setSidebarLayout(area: SidebarArea, layout: RowLayout | null): void {
    replaceSidebarRows({ ...sidebarRows.value, [area]: layout });
  }

  /**
   * キーの割り当て（20260921-keybinding-customization。design「store」・D2）。**既定との差だけ**を持つ（`keys/keyPrefs.ts`）。読み込みは値ごとに落とす（AC8）。
   * ブラウザごと（herdr のキー設定はクライアントの機器の設定）。
   */
  const keyPrefs = ref<KeyPrefs>(loadKeyPrefs(initial["keys"]));
  /**
   * 解決した割り当ての表。`KeyRouter`（`main.ts` が変わるたびに差し替える）・キー一覧・トースト・通知の案内文が**同じ表**を見る。
   * 割り当てが変わったときだけ作り直す（押すたびには作らない）。
   */
  // 独自コマンド（20260927-custom-command-keys）の一覧も渡す——サーバの一覧が変われば表も作り直す（一覧に無いコマンドの割り当ては載らない）。
  const commands = useCommandsStore();
  const keymap = computed<ResolvedKeymap>(
    () => resolveKeymap(keyPrefs.value, commandKeyDefs(commands.catalog)).keymap,
  );
  /**
   * navigate モードの6操作（20260923-navigate-mode-keys。design「store」）の解決した表。
   * `keyPrefs.navigateKeys` は `bindings`/`prefix` とは別の**内容**の表なので、専用の computed で分ける
   * （`resolveNavigateKeymap` は `navigateKeys` だけを読み、`bindings`/`prefix` の影響を受けない）。
   * ただし `keyPrefs` は1つの `ref` なので、`replaceKeyPrefs` が差し替えるたびに（`bindings`・`prefix`・
   * `navigateKeys` のどれを変えたときでも）`keymap`/`navigateKeymap` は両方とも作り直される——
   * これは既存の `keymap`（prefix と bindings をまとめて1つの ref で持つ）と同じトレードオフで、
   * **中身**（実際に変えていない側の割り当て）は変わらない。`NavigateMode`（`main.ts` が変わるたびに
   * 差し替える）・`HelpDialog`（「移動」群）が同じ表を見る。
   */
  const navigateKeymap = computed<ResolvedNavigateKeymap>(
    () => resolveNavigateKeymap(keyPrefs.value.navigateKeys).keymap,
  );

  /**
   * 差し替えて保存する。**保存する形（`serializeKeyPrefs`）を読み直した結果を採る**——呼び出し側が検証（`validateAssignment`）を済ませているが、**読めない値**（構文が通らない文字列・
   * 送れない prefix）を渡されても反映せず捨てる（読み込みと同じ落とし方。二重の守り）。衝突・予約は読み込みの段では見ず、解決（`resolveKeymap`）が同じ規則で落とす（保存は残る）。
   * 状態も保存も同じなら何もしない（keymap を作り直さない・書かない）。**保存が状態と違うとき（壊れた `keys` が残っている等）は、状態はそのまま保存だけを直す**。差が無くなれば `keys` ごと消す。
   */
  function replaceKeyPrefs(next: KeyPrefs): void {
    const normalized = loadKeyPrefs(serializeKeyPrefs(next));
    const serialized = serializeKeyPrefs(normalized);
    const sameState =
      JSON.stringify(serialized ?? null) ===
      JSON.stringify(serializeKeyPrefs(keyPrefs.value) ?? null);
    const sameStored =
      JSON.stringify(serialized ?? null) === JSON.stringify(readPrefs()["keys"] ?? null);
    if (sameState && sameStored) return;
    if (!sameState) keyPrefs.value = normalized;
    writePrefs({ keys: serialized });
  }

  /**
   * 色の個別の上書き（20260922-theme-custom-overrides。design「store」・herdr の `[theme.custom]` 相当）。**既定との差だけ**を持つ
   * （`theme/themeOverrides.ts`）。読み込みは値ごとに落とす（AC8）。ブラウザごと（テーマの設定と同じ）。
   */
  const themeOverrides = ref<ThemeOverrides>(loadThemeOverrides(initial["themeOverrides"]));

  /**
   * 同じブラウザの別のウィンドウ・タブで割り当てが変わったら追従する。`writePrefs` は書くたびに保存された全体を読んで項目だけ差し替えるので、ほかの設定は先の変更を消さないが、
   * `keys`／`themeOverrides` は 1 つのまとまりをメモリの状態から丸ごと書く——追従しないと、古い状態から別の変更をしたとき、先に保存された変更を上書きしてしまう。
   * `storage` は**ほかの**ウィンドウの書き込みでだけ発火する（自分の書き込みでは来ない）。
   */
  window.addEventListener("storage", () => {
    const fresh = loadKeyPrefs(readPrefs()["keys"]);
    if (
      JSON.stringify(serializeKeyPrefs(fresh) ?? null) !==
      JSON.stringify(serializeKeyPrefs(keyPrefs.value) ?? null)
    )
      keyPrefs.value = fresh;
    // 20260922-theme-custom-overrides：色の上書きも同じ理由で追従する（同じ listener の中でまとめて見る。listener を増やさない）。
    const freshOverrides = loadThemeOverrides(readPrefs()["themeOverrides"]);
    if (
      JSON.stringify(serializeThemeOverrides(freshOverrides) ?? null) !==
      JSON.stringify(serializeThemeOverrides(themeOverrides.value) ?? null)
    )
      themeOverrides.value = freshOverrides;
    // 20260927-sidebar-row-tokens：行の並び（`sidebarRows`）も 2 つの区画を 1 つのまとまりとして丸ごと書くので、同じ理由で追従する。
    const freshRows = loadSidebarRows(readPrefs()["sidebarRows"]);
    if (JSON.stringify(freshRows) !== JSON.stringify(sidebarRows.value))
      sidebarRows.value = freshRows;
  });

  /**
   * 同じブラウザの別のウィンドウ・タブでの変更に追従する（PR #12 から取り込み。枠の描画モード・隙間は
   * 20260926-pane-frame-auto-mode）。この 6 項目はどれも
   * 単純な値の「常に書く」形なので、保存値を読み直して違えば置き換えるだけでよい。
   */
  window.addEventListener("storage", () => {
    const prefs = readPrefs();
    viewTitleVisible.value = prefs["viewTitleVisible"] !== false;
    workViewButtonVisible.value = prefs["workViewButtonVisible"] !== false;
    connectionViewButtonVisible.value = prefs["connectionViewButtonVisible"] !== false;
    agentHeaderActions.value = loadAgentHeaderActions(prefs["agentHeaderActions"]);
    agentActionSettings.value = loadAgentActionSettings(prefs["agentActionSettings"], prefs["agentHeaderActions"]);
    systemFooterSettings.value = loadSystemFooterSettings(prefs["systemFooterSettings"]);
    statuslineSettings.value = loadStatuslineSettings(prefs["statuslineSettings"]);
    const nextPosition = loadTabBarPosition(prefs["tabBarPosition"]);
    if (nextPosition !== tabBarPosition.value) tabBarPosition.value = nextPosition;
    const nextAlways = loadTabBarAlways(prefs["tabBarAlways"]);
    if (nextAlways !== tabBarAlways.value) tabBarAlways.value = nextAlways;
    const nextRight = loadTabBarRightEntries(prefs["tabBarRight"]);
    if (JSON.stringify(nextRight) !== JSON.stringify(tabBarRight.value))
      tabBarRight.value = nextRight;
    const nextSeparator = loadTabBarRightSeparator(prefs["tabBarRightSeparator"]);
    if (nextSeparator !== tabBarRightSeparator.value) tabBarRightSeparator.value = nextSeparator;
    const nextOuter = loadPaneOuterBorders(prefs["paneOuterBorders"]);
    if (nextOuter !== paneOuterBorders.value) paneOuterBorders.value = nextOuter;
    const nextBorders = loadPaneBorders(prefs["paneBorders"]);
    if (nextBorders !== paneBorders.value) paneBorders.value = nextBorders;
    const nextGaps = loadPaneGaps(prefs["paneGaps"]);
    if (nextGaps !== paneGaps.value) paneGaps.value = nextGaps;
    const nextUiStyle = loadUiStyle(prefs["uiStyle"]);
    if (nextUiStyle !== uiStyle.value) uiStyle.value = nextUiStyle;
    const nextInitial = loadDisplayPanelInitial(prefs["displayPanelInitial"]);
    if (nextInitial !== displayPanelInitial.value) displayPanelInitial.value = nextInitial;
    const nextDock = loadDisplayPanelDock(prefs["displayPanelDock"]);
    if (nextDock !== displayPanelDock.value) displayPanelDock.value = nextDock;
    const nextEdge = loadDisplayBandEdge(prefs["displayBandEdge"]);
    if (nextEdge !== displayBandEdge.value) displayBandEdge.value = nextEdge;
  });

  /**
   * 差し替えて保存する。`replaceKeyPrefs`（上の「キーの割り当て」節）と同じ形：読み直して正規化し、二重の守り（読めない値は
   * 反映せず捨てる）、状態も保存も同じなら何もしない、保存が状態と違うときは保存だけを直す、差が無くなれば `themeOverrides`
   * ごと消す。
   */
  function replaceThemeOverrides(next: ThemeOverrides): void {
    const normalized = loadThemeOverrides(serializeThemeOverrides(next));
    const serialized = serializeThemeOverrides(normalized);
    const sameState =
      JSON.stringify(serialized ?? null) ===
      JSON.stringify(serializeThemeOverrides(themeOverrides.value) ?? null);
    const sameStored =
      JSON.stringify(serialized ?? null) === JSON.stringify(readPrefs()["themeOverrides"] ?? null);
    if (sameState && sameStored) return;
    if (!sameState) themeOverrides.value = normalized;
    writePrefs({ themeOverrides: serialized });
  }

  /** ある CSS 変数の、明るいとき／暗いときどちらかの上書きを差し替える。 */
  function setThemeOverride(bucket: ThemeOverrideBucket, key: CssVar, value: string): void {
    replaceThemeOverrides(withOverride(themeOverrides.value, bucket, key, value));
  }

  /** ある CSS 変数の、明るいとき／暗いときどちらかの上書きを外す（既定へ戻す。AC6）。 */
  function resetThemeOverride(bucket: ThemeOverrideBucket, key: CssVar): void {
    replaceThemeOverrides(withoutOverride(themeOverrides.value, bucket, key));
  }

  /** すべての上書きを既定へ戻す（AC7。`themeOverrides` を消す）。 */
  function resetAllThemeOverrides(): void {
    replaceThemeOverrides(emptyThemeOverrides());
  }

  /** prefix を変える（chord。null は既定へ）。反映と保存を同時に行う（確定ボタンを置かない。AC8）。 */
  function setKeyPrefix(chord: string | null): void {
    replaceKeyPrefs(withPrefix(keyPrefs.value, chord));
  }

  /** ある操作の割り当てを差し替える（空配列は「割り当てなし」）。既定と同じ内容になれば上書きを消す。 */
  function setKeyBindings(id: KeyTargetId, bindings: readonly string[]): void {
    replaceKeyPrefs(withBindings(keyPrefs.value, id, bindings));
  }

  /** ある操作の上書きを消す（既定へ戻す。AC9）。 */
  function resetKeyAction(id: KeyTargetId): void {
    replaceKeyPrefs(withoutBindings(keyPrefs.value, id));
  }

  /**
   * navigate モードの1操作（`navigate_pane_left` 等）の割り当てを差し替える（20260923-navigate-mode-keys。
   * AC1・AC6）。`setKeyBindings` と同じ流儀——空配列は「割り当てなし」、既定と同じ内容になれば上書きを消す。
   */
  function setNavigateKeyBindings(id: NavigateKeyId, bindings: readonly string[]): void {
    replaceKeyPrefs(withNavigateBinding(keyPrefs.value, id, bindings));
  }

  /** navigate モードの1操作の上書きを消す（既定へ戻す。AC5）。 */
  function resetNavigateKey(id: NavigateKeyId): void {
    replaceKeyPrefs(withoutNavigateBinding(keyPrefs.value, id));
  }

  /** prefix を既定へ戻す（AC9）。 */
  function resetKeyPrefix(): void {
    replaceKeyPrefs(withPrefix(keyPrefs.value, null));
  }

  /** すべてを既定へ戻す（AC9。`keys` を消す）。 */
  function resetAllKeys(): void {
    replaceKeyPrefs(emptyKeyPrefs());
  }

  return {
    systemFooterSettings, setSystemFooterSettings,
    statuslineSettings, setStatuslineSettings,
    agentHeaderActions,
    summarySettings,summaryConfigured,clearSummarySettings,bindSummaryWriter,applySummarySettings,
    setAgentHeaderActions,
    agentActionSettings,
    setAgentActionSettings,
    setSummarySettings,
    statusSymbols,
    keyboardLockInFullscreen,
    paneFrameThickness,
    viewTitleVisible,
    setViewTitleVisible,
    workViewButtonVisible,
    setWorkViewButtonVisible,
    connectionViewButtonVisible,
    setConnectionViewButtonVisible,
    paneAgentNameVisible,
    tabBarPosition,
    tabBarAlways,
    setTabBarAlways,
    tabBarRight,
    tabBarRightSeparator,
    paneOuterBorders,
    paneBorders,
    paneGaps,
    uiStyle,
    scrollback,
    fileLocality,
    setFileLocality,
    newCwdPolicy,
    newCwdPath,
    newCwdPreferProjectDir,
    shellCwdTracking,
    displayScriptEnabled,
    setDisplayScriptEnabled,
    displayPanelInitial,
    displayPanelDock,
    displayBandEdge,
    setDisplayPanelInitial,
    setDisplayPanelDock,
    setDisplayBandEdge,
    theme,
    themeAuto,
    buttonTheme,
    themeLight,
    themeDark,
    systemDark,
    effectiveTheme,
    keyPrefs,
    keymap,
    navigateKeymap,
    themeOverrides,
    sidebarRows,
    spacesLayout,
    agentsLayout,
    replaceSidebarRows,
    setSidebarLayout,
    setStatusSymbols,
    setKeyboardLockInFullscreen,
    setPaneFrameThickness,
    setPaneAgentNameVisible,
    setTabBarPosition,
    setTabBarRight,
    addTabBarRightEntry,
    removeTabBarRightEntry,
    moveTabBarRightEntry,
    updateTabBarRightEntry,
    setTabBarRightSeparator,
    setPaneOuterBorders,
    setPaneBorders,
    setPaneGaps,
    setUiStyle,
    setScrollback,
    setNewCwdPolicy,
    setNewCwdPath,
    setNewCwdPreferProjectDir,
    setShellCwdTracking,
    setTheme,
    setThemeAuto,cycleThemeMode,
    setButtonTheme,
    setThemeLight,
    setThemeDark,
    replaceKeyPrefs,
    setKeyPrefix,
    setKeyBindings,
    resetKeyAction,
    resetKeyPrefix,
    resetAllKeys,
    setNavigateKeyBindings,
    resetNavigateKey,
    replaceThemeOverrides,
    setThemeOverride,
    resetThemeOverride,
    resetAllThemeOverrides,
  };
});
