<script setup lang="ts">
import PaneStatusline from "./PaneStatusline.vue";
import { pluginMobileDisplay } from "../display/pluginDisplay.js";
import { useExtensionsStore } from "../store/extensions.js";
import { configuredAgentActions, headerActionsFor, type AgentHeaderAction } from "@sodashitsu/protocol";
import { useConversationWindowStore } from "../store/conversationWindow.js";
import ShortcutNumber from "./ShortcutNumber.vue";
import { computed, inject, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  ActionDispatcherKey,
  ConnectionKey,
  DisplayHostKey,
  TerminalRegistryKey,
} from "../injection.js";
import { isScriptFormat } from "../display/framePage.js";
import { floatZ } from "../display/floatGeometry.js";
import { resolvePaneDisplays, type LayoutResult } from "../display/paneDisplayLayout.js";
import {
  NO_NEIGHBORS,
  resolvePaneChrome,
  type PaneSide,
  type PaneSides,
} from "../layout/paneChrome.js";
import type { Side as PaneSide2 } from "../display/paneDisplayLayout.js";
import { paneNameOf, depthFirstPaneIds } from "@sodashitsu/client-core";
import { getCellSize } from "../term/measure.js";
import { useDisplayStore } from "../store/display.js";
import { useNormalSessionStore } from "../store/normalSession.js";
import DisplayDropZones from "./DisplayDropZones.vue";
import DisplayFloat from "./DisplayFloat.vue";
import PaneActions from "./PaneActions.vue";
import DragPreview from "./DragPreview.vue";
import StateIcon from "./StateIcon.vue";
import { useSeenStore, displayStateFor } from "../store/seen.js";
import PaneBands from "./PaneBands.vue";
import PanePanel from "./PanePanel.vue";
import { useSettingsStore } from "../store/settings.js";
import { useUiStyle } from "../composables/useUiStyle.js";
import { useViewStore } from "../store/view.js";
import { watchDragInterrupt } from "../store/dragInterrupt.js";
import { zoneAt, type Zone } from "../term/paneDragZone.js";

/**
 * pane の枠（design M7 の後半「pane の枠の右クリックは常にメニューを開く」。D110）。`PaneLayout` が葉（測る要素）の外側を
 * これで包む——枠の太さの分は葉の外なので、`ViewSync` が葉で測る cols/rows に入らない（端末の外の縁になる）。
 *
 * - 枠（`.pane-frame-edge`）の右クリックは、その pane の `rightClick` の設定やアプリのマウスの報告に関わらず、常に pane の
 *   メニューを開く（`MouseBridge` は端末の上の右クリックだけを振り分ける）。「右クリックを pane に送る」にした pane で、
 *   マウスを使うアプリが動いている間も、ここからメニューを開いて戻せる。
 * - 枠の押下は、その pane を選んで端末にフォーカスする（M1。枠そのものにはフォーカスを移さない）。
 * - キーボード：枠は APG の menu button（`role=button`・`aria-haspopup=menu`）で、Enter・Space・↓・Shift+F10・
 *   ContextMenu キーでメニューを開く。メニューを Esc で閉じると枠へ戻る（`ContextMenu`）。**Tab で止まるのは選ばれている
 *   pane（`view.focusedPaneId`）の枠だけ**（roving tabindex。`TerminalPane` の端末の入力欄も同じ。独立点検 #2）——端末は Tab を
 *   そのまま受け取るので、ほかの pane の端末や枠が Tab の順に並んでいると、先頭の pane の端末で止まって 2 つ目以降の pane の枠へ
 *   届かなかった。pane を prefix のキー（`h/j/k/l`・`Tab`）で選び、端末の外（tab バー）から Tab で来る。
 * - 枠の中（枠そのもの・端末）にフォーカスがあるまま枠が消える（pane を閉じた）と、フォーカスは body に落ちる。そのときは選ばれて
 *   いる pane の端末へ移す（独立点検 #4：選ばれていない pane のメニューから「閉じる」を選ぶと、`focusedPaneId` が変わらないので
 *   ほかに移す処理が無かった）。
 * - 枠は端末（葉）の後ろに敷き、葉を `position: relative` で上に重ねる——枠の要素は端末を包まないので、操作できる要素の
 *   入れ子にならない。
 * - エージェント名の可視ラベル（`.pane-frame-name`。20260922-appearance-settings-rest。opt-in・AC11）は、
 *   **`.pane-frame-body`（端末）より後の兄弟**として置く——`z-index:auto` の重なりは DOM 順で後のものが
 *   上に来るため、枠（`.pane-frame-edge`）の中に置くと端末の不透明な内容の下に隠れて見えなくなる
 *   （taskcheck がスクリーンショットで実際に発見した不具合。`pointer-events: none` で端末のクリックは妨げない）。
 *
 * `enabled` が false（モバイルの `MobileShell`・単体テスト）なら枠を描かず、ストアにも触れない（`enabled` は作った後に
 * 変えない前提。モバイルは葉を PTY の大きさの縮小の枠に置くので、縁を足すと端末がはみ出る）。
 *
 * 余白は辺ごとに決める（20260926-pane-frame-auto-mode。`layout/paneChrome.ts`）。`multiPane`（tab が分割されているか）と
 * `neighbors`（どの辺に隣の pane があるか）は `PaneLayout` が渡す。枠を描かない（`framed` が偽）ときは外周の余白・選択の強調・
 * 名前を描かない。tabindex とメニューを開くキーは枠の有無に関わらず同じ。
 */
const props = defineProps<{
  paneId: string;
  enabled?: boolean;
  presentationOnly?: boolean;
  multiPane?: boolean;
  neighbors?: PaneSides;
}>();

const actions = inject(ActionDispatcherKey, undefined);
const connection = inject(ConnectionKey, null);
const conversationWindow = props.enabled ? useConversationWindowStore() : null;
const registry = inject(TerminalRegistryKey, undefined);
const session = props.enabled ? useNormalSessionStore() : null;
const shortcutNumber = computed(() => {
  const tab = view?.tabId ? session?.tabs.get(view.tabId) : undefined;
  if (!tab || props.presentationOnly) return undefined;
  const ids = depthFirstPaneIds(tab.layout).filter((id) => {
    const p = session?.panes.get(id);
    return p && !p.virtual;
  });
  const index = ids.indexOf(props.paneId);
  return index >= 0 ? index + 1 : undefined;
});
const view = props.enabled ? useViewStore() : null;
const settings = props.enabled ? useSettingsStore() : null;
const seen = props.enabled ? useSeenStore() : null;
const agentState = computed(() => {
  const agent = session?.panes.get(props.paneId)?.agent;
  return agent
    ? displayStateFor(agent, seen!.getSeenSeq(agent.instanceId, agent.serverSeenSeq))
    : null;
});
const pluginTab = computed(() => {
  const pane = session?.panes.get(props.paneId);
  const tab = pane ? session?.tabs.get(pane.tabId) : undefined;
  return pane?.virtual || !tab?.displayPaneId ? tab?.plugin : undefined;
});
const edge = ref<HTMLElement | null>(null);
/** モダンの**配置**か（pane の枠の操作ボタン。20261008-ui-style PR4）。1 列の画面では様式の配置を使わない（`useUiStyle` の `modernLayout`）。`enabled` でないとき（モバイル・単体テスト）は、ストアに触れない。 */
const modern = props.enabled && !props.presentationOnly ? useUiStyle().modernLayout : null;

// --- 表示の面（パネル・帯。20261007-soda-extensions）。`enabled` のときだけ（モバイル・単体テストはストアに触れない）。---------------------------
const displays = props.enabled ? useDisplayStore() : null;
const extensions = props.enabled ? useExtensionsStore() : null;
const displayHost = inject(DisplayHostKey, undefined);
/** その pane のどれかの面にフォーカスがある（操作中。端末を薄くする）。 */
const displayEngaged = computed(() => {
  // Presentation containers hold the app itself, rather than a background terminal.
  if (props.presentationOnly) return false;
  const id = displays?.focusedDisplayId;
  return !!displays && id != null && displays.infos.get(id)?.paneId === props.paneId;
});
const bodyEl = ref<HTMLElement | null>(null);
/** つまみをドラッグしている間の、案内の線（側と、その側のいま指している大きさ px）。無ければ null。 */
const guide = ref<{ side: PaneSide2; px: number } | null>(null);
const bodySize = ref({ w: 0, h: 0 });
let bodyObserver: ResizeObserver | null = null;
onMounted(() => {
  if (!props.enabled || typeof ResizeObserver === "undefined" || !bodyEl.value) return;
  bodyObserver = new ResizeObserver((entries) => {
    const r = entries[0]?.contentRect;
    if (r) bodySize.value = { w: r.width, h: r.height };
  });
  bodyObserver.observe(bodyEl.value);
});
onBeforeUnmount(() => {
  bodyObserver?.disconnect();
  displays?.setLayoutSnapshot(props.paneId, null);
});
/** pane の端末のセルの大きさ（px）。取れなければ 9×18。 */
const cellSize = computed(() => {
  void bodySize.value; // 大きさが変わったら読み直す
  const term = registry?.get(props.paneId)?.term;
  if (!term) return { width: 9, height: 18 };
  const c = getCellSize(term);
  return { width: c.width > 0 ? c.width : 9, height: c.height > 0 ? c.height : 18 };
});

/**
 * 面の割り付け（帯・トレイ・パネル。20261008-display-layout）。**本体の箱が 0×0 の間は、面の部品を 1 つも載せない**（全部が自動でたたまれた形を、いったん描かない）。
 * 計算が例外を投げたら、面なしへ落とす（面は出ないが pane は生きる）。
 */
const layout = computed<LayoutResult | null>(() => {
  if (!displays || bodySize.value.w <= 0 || bodySize.value.h <= 0) return null;
  try {
    const all = displays.all.filter(
      (d) =>
        d.paneId === props.paneId &&
        !displays.mainFaceIds.has(d.id) &&
        d.name !== pluginTab.value?.display &&
        d.name !== pluginMobileDisplay(pluginTab.value, extensions?.list?.extensions),
    );
    if (all.length === 0) return null;
    const bands: Parameters<typeof resolvePaneDisplays>[0]["bands"] = [];
    const panels: Parameters<typeof resolvePaneDisplays>[0]["panels"] = [];
    const floatRects: Parameters<typeof resolvePaneDisplays>[0]["floatRects"] = {};
    all.forEach((d, seq) => {
      const f = displays.effectiveOf(d);
      if (d.kind === "band")
        bands.push({
          id: d.id,
          seq,
          size: displays.bandHeightOf(d),
          edge: f.edge ?? "top",
          collapsed: f.collapsed,
          script:
            isScriptFormat(d.format) &&
            displays.scriptCapable &&
            settings?.displayScriptEnabled === true,
        });
      else {
        panels.push({
          id: d.id,
          seq,
          size: d.size,
          dock: f.dock ?? "right",
          collapsed: f.collapsed,
        });
        const rect = displays.faceRectOf(d); // 記憶の矩形（窓を開く操作が書く）。無ければ割り付けが初めの矩形を使う
        if (rect) floatRects[d.id] = rect;
      }
    });
    const sides = ["right", "left", "top", "bottom"] as const;
    const active: Partial<Record<(typeof sides)[number], string>> = {};
    const sideSizes: Partial<Record<(typeof sides)[number], number>> = {};
    for (const side of sides) {
      const a = displays.activeBySide.get(`${props.paneId}|${side}`);
      if (a) active[side] = a;
      const size = displays.sideSizeOf(props.paneId, side);
      if (size !== undefined) sideSizes[side] = size;
    }
    return resolvePaneDisplays({
      paneW: bodySize.value.w,
      paneH: bodySize.value.h,
      cellW: cellSize.value.width,
      cellH: cellSize.value.height,
      bands,
      panels,
      active,
      sideSizes,
      floatRects,
      trayEdgeDefault: settings?.displayBandEdge ?? "top",
    });
  } catch (e) {
    console.error("display layout failed", e instanceof Error ? e.name : "error"); // 中身・題は書かない
    return null;
  }
});
/** 固定の部品の位置が変わる割り付け（帯の上下・たたみ・トレイの行・「ほか N 件」）の署名。 */
const placementOf = (l: LayoutResult): string =>
  JSON.stringify([
    l.bands,
    l.tray.edge,
    l.tray.row,
    l.tray.hostBandId,
    l.tray.buttons.length,
    l.floats,
  ]);
const showEdge = (edge: "top" | "bottom"): boolean => {
  const l = layout.value;
  if (!l) return false;
  const here = edge === "top" ? l.bands.top : l.bands.bottom;
  return (
    here.length > 0 || (l.tray.edge === edge && (l.tray.row === "own" || l.bands.more.length > 0))
  );
};
const docks = computed(() => layout.value?.docks ?? null);
/** この pane の面を D&D している間の、落とせる場所の表示（`DisplayDropZones`）。いまの置き場所は、つかんでいる面の側。 */
const dropZones = computed(() => {
  const d = displays?.dockDrag;
  if (!d || d.paneId !== props.paneId) return null;
  const cur = displays.infos.get(d.id);
  // 浮いた窓をその場で動かしている間は、縁に寄せたときだけ落とせる場所を出す。
  if (d.floatMove && d.zone === null) return null;
  return {
    zone: d.zone,
    current: cur ? (displays.effectiveOf(cur).dock ?? null) : null,
    release: d.floatMove === true,
  };
});
/** 中央（浮いた窓）を落とせる場所にするか（窓の動ける領域が分かっている間だけ）。 */
const floatDroppable = computed(() => !!displays?.canOpenFloat(props.paneId));
/** 浮いた窓の層: 出す窓（出た順）と `z-index`（重なりの順。`v-for` の並びは変えない）。 */
const floats = computed(() => layout.value?.floats ?? []);
const floatArea = computed(() => layout.value?.floatArea ?? null);
const floatZOf = (id: string): number => floatZ(displays?.floatOrder.get(props.paneId) ?? [], id);
/** 開いている窓（pane が小さくて自動でたたまれている窓も）。並びの記憶を捨てないために使う。 */
const openFloatIds = computed(() =>
  (displays?.all ?? [])
    .filter((d) => d.paneId === props.paneId && d.kind === "panel")
    .filter((d) => {
      const f = displays!.effectiveOf(d);
      return f.dock === "float" && !f.collapsed;
    })
    .map((d) => d.id),
);
watch(
  () => [floats.value.map((f) => f.id).join(","), openFloatIds.value.join(",")],
  () =>
    displays?.syncFloatOrder(
      props.paneId,
      floats.value.map((f) => f.id),
      openFloatIds.value,
    ),
  { immediate: true },
);

/**
 * つまみのドラッグの間の案内の線の位置（本体の箱を基準。`.pane-frame-guide`）。左右の側は、端末の領域の高さに沿った縦線（`left`/`right` が側の縁から `px`）、
 * 上下の側は、本体の幅いっぱいの横線（`top`/`bottom` が、その側の外にある帯の行の分と `px`）。右だけのときの見える位置は、今までと同じ。
 */
const guideStyle = computed(() => {
  const g = guide.value;
  const l = layout.value;
  if (!g || !l) return null;
  const t = l.terminal;
  const topRows = t.y - (l.docks.top?.size ?? 0);
  const bottomRows = bodySize.value.h - (t.y + t.h) - (l.docks.bottom?.size ?? 0);
  if (g.side === "right")
    return {
      right: `${g.px}px`,
      top: `${t.y}px`,
      height: `${t.h}px`,
      width: "3px",
      marginRight: "-1.5px",
    };
  if (g.side === "left")
    return {
      left: `${g.px}px`,
      top: `${t.y}px`,
      height: `${t.h}px`,
      width: "3px",
      marginLeft: "-1.5px",
    };
  if (g.side === "top")
    return {
      top: `${topRows + g.px}px`,
      left: "0px",
      right: "0px",
      height: "3px",
      marginTop: "-1.5px",
    };
  return {
    bottom: `${bottomRows + g.px}px`,
    left: "0px",
    right: "0px",
    height: "3px",
    marginBottom: "-1.5px",
  };
});

// --- 割り付けが変わったときの備えと、結果の写し --------------------------------------------------------------------------------
// フォーカスのあった部品（見出し・トレイ・つまみ）が、自動のたたみ・プログラムの close・指定の変更で消えても、フォーカスを `body` に落とさない。
// 描き直しの前（pre）にフォーカスの場所を控え、描き直しの後（post）に、控えが真で、いま `body` か文書に無く、modal のダイアログが開いていなければ、端末へ移す
// （`host.focusTerminal` は pane の選択も変えるので、もともと `body` にあったフォーカスや、modal の下では動かさない）。
let focusWasInChrome = false;
watch(
  layout,
  () => {
    const a = document.activeElement;
    focusWasInChrome =
      a instanceof Element &&
      bodyEl.value?.contains(a) === true &&
      a.closest("[data-display-chrome], [data-display-tray], [data-pane-panel-resize]") !== null;
  },
  { flush: "pre" },
);
watch(
  layout,
  (l) => {
    if (displays) {
      displays.setLayoutSnapshot(
        props.paneId,
        l ? { auto: l.auto, floatArea: l.floatArea, placement: placementOf(l) } : null,
      );
    }
    const a = document.activeElement;
    if (
      focusWasInChrome &&
      (a === null || a === document.body || !a.isConnected) &&
      !view?.modalOpen &&
      (view?.screen ?? "base") === "base"
    )
      displayHost?.focusTerminal(props.paneId);
    focusWasInChrome = false;
  },
  { flush: "post" },
);

/** 利用者が付けた名前 → エージェント名 → 端末のタイトル の順に拾う。どれも無ければ空。 */
const paneName = computed(() => {
  const pane = session?.panes.get(props.paneId);
  if (!pane) return "";
  return settings?.paneAgentNameVisible
    ? paneNameOf(pane)
    : pane.label || pane.title || `pane ${props.paneId.slice(0, 8)}`;
});
/** pane そのものの名前。枠の `aria-label` は**メニューボタン**の名前なので流用しない（AC8）。 */
const paneLabel = computed(() => (paneName.value ? `pane「${paneName.value}」` : "pane"));
/** 枠（メニューボタン）の名前。 */
const label = computed(() =>
  paneName.value ? `pane「${paneName.value}」のメニュー` : "pane のメニュー",
);
/** 選ばれている pane の枠だけを Tab で止まる場所にする（roving tabindex。独立点検 #2）。 */
const selected = computed(() => view?.focusedPaneId === props.paneId);
const root = ref<HTMLElement | null>(null);

const chrome = computed(() =>
  settings
    ? resolvePaneChrome(
        settings.paneBorders,
        settings.paneGaps,
        !!props.multiPane,
        props.neighbors ?? NO_NEIGHBORS,
      )
    : null,
);
const framed = computed(() => !!chrome.value?.framed);
/** 余白の無い辺がある：枠のフォーカスの見え方を端末の上に重ねて出す（decisions D4）。 */
const flush = computed(() => !!chrome.value && Object.values(chrome.value.padded).some((p) => !p));

/**
 * legend の分の余白を確保するか（20260923-pane-name-dnd-swap）。**名前が無い pane も含め、設定が
 * 有効な間はすべての pane に同じ余白を入れる**——pane ごとに有無が割れると、隣り合う pane の上端が
 * そろわなくなる（同じ tab 内の分割は上端をそろえる前提のレイアウトのため）。
 */
const reserveNameSpace = computed(
  () => !!(props.enabled && !props.presentationOnly && framed.value),
);
/**
 * 枠線に埋め込む名前表示を出すか（20260923-pane-name-dnd-swap。herdr の見た目に寄せた。design「4.」）。
 * 名前が無ければ枠も出さない——空の legend は意味が無い（decisions.md D9）。
 */
const showBorder = computed(() => !!(reserveNameSpace.value && paneName.value));

const PANE_GAP = "var(--soda-pane-gap, 4px)";
/** 名前の行の高さ。クラシックは操作ボタンに合わせて28px、モダンはテーマの値を使う。 */
const nameRowH = computed(() =>
  modern?.value ? "var(--soda-shape-name-h, 1.2em)" : showPaneButtons.value ? "28px" : "1.2em",
);
/** 辺ごとの余白。値そのもの（px）は `App.vue` が `settings.paneFrameThickness` から配る CSS 変数。 */
const padStyle = computed(() => {
  if (props.presentationOnly) return { padding: "0px" };
  const c = chrome.value;
  if (!c) return undefined;
  const side = (s: PaneSide): string => (c.padded[s] ? PANE_GAP : "0px");
  return {
    // 操作ボタンの上下に同じ余白を残す名前の行の高さ。
    paddingTop: reserveNameSpace.value
      ? c.padded.top && !showPaneButtons.value
        ? `calc(${PANE_GAP} + ${nameRowH.value})`
        : nameRowH.value
      : side("top"),
    paddingRight: side("right"),
    paddingBottom: side("bottom"),
    paddingLeft: side("left"),
    // 名前の行に操作ボタンが並ぶとき、名前の最大幅から引く分。
    ...(actionsWidthPx.value > 0 ? { "--soda-pane-actions-w": `${actionsWidthPx.value}px` } : {}),
  };
});
/** 今このpaneがドラッグのドロップ候補になっているか（別の PaneFrame インスタンスがドラッグ元）。 */
const isDropTarget = computed(() => {
  const drag = view?.paneDrag;
  return !!drag && drag.overPaneId === props.paneId && drag.sourcePaneId !== props.paneId;
});
/**
 * ドロップ候補になっているとき、ホバー中のゾーン（縁/中央。20260924-pane-dnd-split-move）。
 * `isDropTarget` が false のときは無意味なので null。
 */
const overZone = computed<Zone | null>(() =>
  isDropTarget.value ? (view?.paneDrag?.overZone ?? null) : null,
);
/** 自分がドラッグ元か（ドラッグ中は自分の名前を薄くする等の見た目に使う）。 */
const isDragSource = computed(() => view?.paneDrag?.sourcePaneId === props.paneId);

// --- 操作ボタン（モダンの様式だけ。20261008-ui-style PR4 の AC19〜AC22）-----------------------------------------------------------------
// ［右へ分割］［下へ分割］［最大化／元に戻す］［閉じる］。今ある操作（分割・拡大表示〔zoom〕・閉じる）を呼ぶだけ。名前の行があるときはその右端、無いときは
// 端末の領域の右上の隅に、ポインタが載っている間・pane が選ばれている間だけ重ねる。ボタンは Tab の順に入れない（`tabindex="-1"`。キーは今のキーで足りる）。
/** 押せる大きさ（px）・ボタンの間・閉じるの前の余分な間・右端の余白。`uiStyle.css` のトークンではなく、並べ方の計算に要る値（見た目は CSS が同じ値を使う）。 */
const BTN = 24;
const BTN_GAP = 2;
const CLOSE_GAP = 6;
const ACTIONS_PAD = 6;
/** 名前が残したい最小の幅（これより狭くなるなら、分割の 2 つを先に隠す）。 */
const NAME_MIN_PX = 48;
/** 名前の箱の左右の余白（0.6em・0.4em×2）が、最大の幅の外に足されるぶんの余裕（px）。名前がボタンに重ならないようにする。 */
const NAME_BOX_SLACK = 8;
const showPaneButtons = computed(
  () => !!props.enabled && !props.presentationOnly && !pluginTab.value,
);
/** 名前の行（確保した上の余白）の右端に出すか。そうでなければ、右上の隅に重ねる。 */
const buttonsInRow = computed(() => reserveNameSpace.value);
const widthFor = (n: number): number => n * BTN + (n - 1) * BTN_GAP + CLOSE_GAP + ACTIONS_PAD;
/** エージェントの居る pane か（［情報］を出す。20261010-agent-usage PR4）。 */
const hasAgent = computed(() => !!session?.panes.get(props.paneId)?.agent);
const agentActions = computed(() => {
  const pane = session?.panes.get(props.paneId);
  const kind = pane?.agent?.kind ?? pane?.agentSession?.kind;
  return kind ? headerActionsFor(kind, !!pane?.agentSession, configuredAgentActions(settings?.agentActionSettings, settings?.agentHeaderActions))
    .filter(action => (action !== 'summary' || kind !== 'copilot') && (!!pane?.agent || ['messages','summary','notes','todos'].includes(action))) : [];
});
const agentSlots = computed(() =>
  bodySize.value.w <= 0
    ? agentActions.value.length
    : Math.max(1, Math.floor((bodySize.value.w - widthFor(7) - NAME_MIN_PX) / 26)),
);
const agentActionCount = computed(() => Math.min(agentActions.value.length, agentSlots.value));
function onAgentAction(action: AgentHeaderAction): void {
  if (action === "notes" || action === "todos") {
    view?.openDialogWithContext({ kind: "sessionTools", paneId: props.paneId, mode: action });
    return;
  }
  if (action === "messages" || action === "summary") {
    conversationWindow?.open(props.paneId, action);
    return;
  }
  if (action === "fork") {
    actions?.openAgentFork(props.paneId);
    return;
  }
  void connection
    ?.request("agent.command", { paneId: props.paneId, action })
    .catch(() =>
      view?.toast("操作できません。エージェントの処理が終わっているか確認してください。"),
    );
}
const infoAvailable = computed(() => showPaneButtons.value && hasAgent.value);
/** ボタンが n 個並んで入る幅か。箱の幅が分からない間（0）は、全部出す。 */
const fits = (n: number): boolean => {
  const w = bodySize.value.w;
  if (w <= 0) return true;
  return w >= widthFor(n) + (buttonsInRow.value && paneName.value ? NAME_MIN_PX : 0) + 12;
};
/** pane が小さくて入りきらないとき、隠す順は 分割の 2 つ → ［情報］（最大化と閉じるは残す）。 */
const showSplitButtons = computed(() =>
  fits((infoAvailable.value ? 7 : 6) + agentActionCount.value),
);
const showInfoButton = computed(() => infoAvailable.value && fits(5 + agentActionCount.value));
/** 極端に狭い pane（最大化と閉じるだけで、名前の入る幅が残らない）では、名前を出さない（ボタンに重なって押せなくなるため）。名前の行にボタンが並ぶときだけ。 */
const nameFits = computed(() => {
  if (!(showPaneButtons.value && buttonsInRow.value)) return true;
  const w = bodySize.value.w;
  return w <= 0 || w >= actionsWidthPx.value + 24;
});
/** 名前の行のとき、名前の最大の幅から引く、ボタンの分（px）。 */
const actionsWidthPx = computed(() =>
  showPaneButtons.value
    ? widthFor(
        4 +
          agentActionCount.value +
          (showSplitButtons.value ? 2 : 0) +
          (showInfoButton.value ? 1 : 0),
      ) + NAME_BOX_SLACK
    : 0,
);
const zoomed = computed(() => {
  const tabId = session?.panes.get(props.paneId)?.tabId;
  return tabId !== undefined && session?.tabs.get(tabId)?.zoomedPaneId === props.paneId;
});
/** 押した pane を選び、端末へフォーカスを戻してから、操作を実行する（閉じる確認のダイアログは、この pane を選んだ状態で開く）。 */
function paneAction(run: () => void): void {
  view?.focusPane(props.paneId);
  registry?.focus(props.paneId);
  run();
}
const onSplit = (dir: "right" | "down"): void =>
  paneAction(() => actions?.splitPane(props.paneId, dir));
const onZoom = (): void => paneAction(() => actions?.zoomPane(props.paneId));
const onClosePane = (): void => paneAction(() => actions?.closePaneWithConfirm(props.paneId));
/** ［情報］: その pane の利用状況の窓を開く／閉じる（端末のフォーカスは動かさない。窓が開くと窓が受け取り、閉じると端末へ戻す）。 */
const onInfo = (): void => {
  view?.focusPane(props.paneId);
  view?.togglePaneInfo(props.paneId);
};
const infoOpen = computed(() => view?.paneInfoPaneId === props.paneId);

const DRAG_THRESHOLD_PX = 6;
let dragStart: { x: number; y: number; pointerId: number } | null = null;
const dragPointer = ref<{ x: number; y: number } | null>(null);

function onEscapeDuringDrag(ev: KeyboardEvent): void {
  if (ev.key !== "Escape") return;
  cancelDrag();
}

function cancelDrag(): void {
  dragStart = null;
  dragPointer.value = null;
  if (view?.paneDrag) view.endPaneDrag();
  window.removeEventListener("keydown", onEscapeDuringDrag);
}

/** ドロップ先の3種（20260924-pane-move-cross-tab。design「クライアント側: ドロップ先の拡張」）。 */
type DropHit =
  | { kind: "pane"; paneId: string; zone: Zone }
  | { kind: "tab"; tabId: string }
  | { kind: "workspace"; workspaceId: string };

/**
 * ドロップ先を優先順位付きで探す（`20260924-pane-dnd-split-move` で確立した pane 縁/中央の判定を、
 * `20260924-pane-move-cross-tab` で tab バー・サイドバーの workspace 行にも拡張。design「クライアント側:
 * ドロップ先の拡張」）: `[data-pane-id]`（同一 tab 内の入れ替え/分割/分割解除）→ `[data-tab-id]`
 * （tab バーの tab）→ `[data-drop-workspace-id]`（サイドバーの workspace 行）。`closest` は最も近い
 * 祖先を返すため、実際にドロップした DOM 位置によって自然にどれか1つだけが見つかる（3つが同時に
 * 候補になることは無い——pane の枠と tab バー・サイドバーは別の DOM 領域）。
 */
function dropTargetAt(x: number, y: number): DropHit | null {
  const el = document.elementFromPoint(x, y);
  if (!el) return null;
  const paneEl = el.closest("[data-pane-id]") as HTMLElement | null;
  if (paneEl?.dataset.paneId) {
    return {
      kind: "pane",
      paneId: paneEl.dataset.paneId,
      zone: zoneAt(paneEl.getBoundingClientRect(), x, y),
    };
  }
  const tabEl = el.closest("[data-tab-id]") as HTMLElement | null;
  if (tabEl?.dataset.tabId) return { kind: "tab", tabId: tabEl.dataset.tabId };
  const wsEl = el.closest("[data-drop-workspace-id]") as HTMLElement | null;
  if (wsEl?.dataset.dropWorkspaceId)
    return { kind: "workspace", workspaceId: wsEl.dataset.dropWorkspaceId };
  return null;
}

/** 名前ラベルの押し下げ。まだドラッグ扱いにしない（閾値を超えるまでは「ただのクリック」。AC-I1・AC-I5）。 */
function onNamePointerDown(ev: PointerEvent): void {
  if (pluginTab.value) return;
  if (ev.button !== 0) return;
  dragStart = { x: ev.clientX, y: ev.clientY, pointerId: ev.pointerId };
  (ev.currentTarget as HTMLElement).setPointerCapture?.(ev.pointerId);
}

function onNamePointerMove(ev: PointerEvent): void {
  if (!dragStart || ev.pointerId !== dragStart.pointerId) return;
  if (!view?.paneDrag) {
    const dx = ev.clientX - dragStart.x;
    const dy = ev.clientY - dragStart.y;
    if (Math.hypot(dx, dy) < DRAG_THRESHOLD_PX) return;
    view?.startPaneDrag(props.paneId);
    window.addEventListener("keydown", onEscapeDuringDrag);
  }
  dragPointer.value = { x: ev.clientX, y: ev.clientY };
  const hit = dropTargetAt(ev.clientX, ev.clientY);
  // 自分が今いる tab 自身は、ドロップしても何も起きない（サーバ側の自分自身ガード。AC9）ので
  // 候補として光らせない（review round1 の nit 指摘——見た目と実際の挙動を一致させる）。
  const ownTabId = session?.panes.get(props.paneId)?.tabId;
  if (hit?.kind === "tab" && hit.tabId !== ownTabId) view?.setPaneDragOverTab(hit.tabId);
  else if (hit?.kind === "workspace") view?.setPaneDragOverWorkspace(hit.workspaceId);
  else if (hit?.kind === "pane") view?.setPaneDragOver(hit.paneId, hit.zone);
  else view?.setPaneDragOver(null, null);
}

/** 離した：ドラッグ済みならドロップを確定、閾値未満ならクリック（枠を押したのと同じ扱い。AC-I5）。 */
function onNamePointerUp(ev: PointerEvent): void {
  if (!dragStart || ev.pointerId !== dragStart.pointerId) return;
  const wasDragging = !!view?.paneDrag;
  // `view.paneDrag.overZone` は使わない（直前の pointermove 時点のもので、離した瞬間の座標とは
  // 理論上ずれうる。ハイライトと実際に呼ぶ RPC が食い違わないよう、pointerup の実座標からその場で
  // 再計算する（design「クライアント側: ドロップ確定」。20260924-pane-dnd-split-move）。
  const hit = wasDragging ? dropTargetAt(ev.clientX, ev.clientY) : null;
  dragStart = null;
  dragPointer.value = null;
  if (wasDragging) {
    view?.endPaneDrag();
    window.removeEventListener("keydown", onEscapeDuringDrag);
    if (hit?.kind === "pane" && hit.paneId !== props.paneId) {
      if (hit.zone === "center") {
        actions?.replacePaneWithDrag(props.paneId, hit.paneId);
      } else {
        actions?.movePaneToEdge(props.paneId, hit.paneId, hit.zone);
      }
      // ドラッグした pane にフォーカスを残す（AC-I4・AC8）。入れ替え前にフォーカスが別の pane に
      // あった場合、`focusedPaneId` を書き換えないと、そちらの pane が新しい位置にフォーカスを
      // 持ち続けてしまう（`swapPaneWith`/`moveToEdge`/`replacePane` は id の参照を変えないため。
      // design の申し送り）。
      view?.focusPane(props.paneId);
      registry?.focus(props.paneId);
    } else if (hit?.kind === "tab") {
      // view の切り替え・focus は `ActionDispatcher` 側（RPC の応答を待ってから。decisions.md D2）。
      actions?.movePaneToTab(props.paneId, hit.tabId);
    } else if (hit?.kind === "workspace") {
      actions?.movePaneToNewTab(props.paneId, hit.workspaceId);
    }
  } else {
    view?.focusPane(props.paneId);
    registry?.focus(props.paneId);
  }
}

function onNamePointerCancel(ev: PointerEvent): void {
  if (dragStart && ev.pointerId !== dragStart.pointerId) return;
  cancelDrag();
}

/*
 * ドラッグ中にダイアログが開いたら、その時点で取り消す（`Sidebar.vue` の幅ドラッグと同じ precedent。
 * design「依拠する既存の事実」）。`showModal()` で文書が inert になったとき、ポインタの捕捉が外れる
 * のか・捕捉先へ `pointerup`/`pointercancel` が届き続けるのかは確かめた出所が無い。分からない挙動に
 * 頼らない（cross-cutting 独立点検で発見。review.md 参照）。
 */
watchDragInterrupt(view, () => {
  if (isDragSource.value) cancelDrag();
});

onBeforeUnmount(() => {
  // ドラッグ中にこの pane 自身が消えた（別クライアントの close 等）ら、リスナーの残留・宙に浮いた
  // ドラッグ状態を残さない（20260923-pane-name-dnd-swap）。
  if (isDragSource.value) cancelDrag();
  if (!view || !root.value?.contains(document.activeElement)) return;
  // 描き直しで入れ替わる新しい端末が自分でフォーカスする（`TerminalPane`）ので、それでも body に落ちていたときだけ移す。
  void nextTick(() => {
    const active = document.activeElement;
    if (active && active !== document.body && active.isConnected) return;
    if (view.focusedPaneId) registry?.focus(view.focusedPaneId);
  });
});

const menuOpen = computed(() => {
  const target = view?.contextMenu?.target;
  return target?.kind === "pane" && target.paneId === props.paneId;
});

function onMenuButton(ev: MouseEvent): void {
  const rect = (ev.currentTarget as HTMLElement).getBoundingClientRect();
  openMenu({ x: rect.left, y: rect.bottom });
}
function openMenu(at: { x: number; y: number }): void {
  actions?.openContextMenu({ kind: "pane", paneId: props.paneId }, at);
}

/** M1：枠の押下でも pane を選び、端末にフォーカスする（枠が Tab で止まる要素でも、クリックではフォーカスを奪わない）。 */
function onMouseDown(ev: MouseEvent): void {
  ev.preventDefault();
  view?.focusPane(props.paneId);
  registry?.focus(props.paneId);
}

/** M7：枠の右クリックは常に pane のメニューを開く（D110）。 */
function onContextMenu(ev: MouseEvent): void {
  ev.preventDefault();
  openMenu({ x: ev.clientX, y: ev.clientY });
}

/** APG の menu button：Enter・Space・↓ で開く。文脈メニューの慣習の Shift+F10・ContextMenu キーでも開く。 */
function onKeydown(ev: KeyboardEvent): void {
  const opens =
    ev.key === "Enter" ||
    ev.key === " " ||
    ev.key === "ArrowDown" ||
    ev.key === "ContextMenu" ||
    (ev.key === "F10" && ev.shiftKey);
  if (!opens || ev.ctrlKey || ev.altKey || ev.metaKey) return;
  ev.preventDefault();
  // `main.ts` の window の keydown（端末の外のキーを `KeyInputController` へ流す）に二重に渡さない。
  ev.stopPropagation();
  const rect = edge.value?.getBoundingClientRect();
  openMenu({ x: rect?.left ?? 0, y: rect?.top ?? 0 });
}
</script>

<template>
  <div
    ref="root"
    class="pane-frame"
    :class="{
      'pane-frame-enabled': enabled,
      'pane-frame-enabled-named': reserveNameSpace,
      'pane-frame-drag-source': isDragSource,
    }"
    :data-pane-id="enabled && !presentationOnly ? paneId : undefined"
    :data-display-pane-id="paneId"
    :role="enabled ? 'group' : undefined"
    :aria-label="enabled ? paneLabel : undefined"
    :aria-current="enabled && selected ? 'true' : undefined"
    :style="padStyle"
  >
    <ShortcutNumber v-if="enabled && !presentationOnly" :number="shortcutNumber" target="pane" />
    <div
      v-if="enabled && !presentationOnly"
      ref="edge"
      class="pane-frame-edge"
      :class="{
        'pane-frame-edge-current': selected && framed,
        'pane-frame-edge-named': showBorder,
        'pane-frame-edge-drop-target': isDropTarget,
        'pane-frame-edge-flush': flush,
      }"
      role="button"
      :tabindex="selected ? 0 : -1"
      aria-haspopup="menu"
      :aria-expanded="menuOpen ? 'true' : 'false'"
      :aria-label="label"
      @mousedown="onMouseDown"
      @contextmenu="onContextMenu"
      @keydown="onKeydown"
    />
    <!-- 表示の面（パネル・帯）の有無で `<slot />` の位置を変えない（葉を作り直さない）: `enabled` のときは常に row > main の中に置く。 -->
    <div v-if="enabled" ref="bodyEl" class="pane-frame-body pane-frame-body-displays">
      <PaneBands v-if="layout && showEdge('top')" edge="top" :pane-id="paneId" :layout="layout" />
      <!-- 4 つの側は、別の位置の `v-if`（1 つの `v-for` にしない。枠〔iframe〕を DOM の中で動かさないため）。 -->
      <PanePanel
        v-if="layout && docks?.top"
        side="top"
        :pane-id="paneId"
        :dock="docks.top"
        @guide="guide = $event"
      />
      <div class="pane-frame-row">
        <PanePanel
          v-if="layout && docks?.left"
          side="left"
          :pane-id="paneId"
          :dock="docks.left"
          @guide="guide = $event"
        />
        <div class="pane-frame-center">
          <div
            class="pane-frame-main"
            :class="{ 'pane-frame-main-dimmed': displayEngaged }"
            data-pane-frame-main
          >
            <slot />
          </div>
          <PaneStatusline v-if="!presentationOnly && session?.panes.get(paneId)?.agent && !session?.panes.get(paneId)?.virtual && settings?.statuslineSettings.enabled" :pane-id="paneId" />
          <!-- 浮いた窓の層（端末の領域の箱の中だけ。`.pane-frame-main` の兄弟なので、操作中に端末を薄くする `opacity` が窓に掛からない）。
               `v-for` は出た順のまま（並べ替えない＝枠〔iframe〕を動かさない）。重なりは `z-index`。 -->
          <div
            v-if="layout && floats.length > 0 && floatArea"
            class="pane-frame-floats"
            data-pane-frame-floats
          >
            <template v-for="f in floats" :key="f.id">
              <DisplayFloat
                v-if="displays?.infos.get(f.id)"
                :info="displays.infos.get(f.id)!"
                :rect="f.rect"
                :area="floatArea"
                :z="floatZOf(f.id)"
              />
            </template>
          </div>
          <!-- 操作ボタン（モダンだけ。名前の行が無いときは、端末の領域の右上の隅に重ねる。浮いた窓の層より下） -->
          <PaneActions
            v-if="showPaneButtons && !buttonsInRow"
            variant="corner"
            :show-split="showSplitButtons"
            :zoomed="zoomed"
            :selected="selected"
            :pane-label="paneLabel"
            :show-info="showInfoButton"
            :show-add-view="!presentationOnly"
            :show-menu="!presentationOnly"
            @menu="onMenuButton"
            @add-view="
              view?.openDialogWithContext({
                kind: 'addView',
                tabId: session!.panes.get(paneId)!.tabId,
                paneId,
              })
            "
            :info-open="infoOpen"
            :agent-actions="agentActions"
            :max-agent-actions="agentSlots"
            @agent="onAgentAction"
            @split="onSplit"
            @info="onInfo"
            @zoom="onZoom"
            @close="onClosePane"
          />
        </div>
        <PanePanel
          v-if="layout && docks?.right"
          side="right"
          :pane-id="paneId"
          :dock="docks.right"
          @guide="guide = $event"
        />
      </div>
      <PanePanel
        v-if="layout && docks?.bottom"
        side="bottom"
        :pane-id="paneId"
        :dock="docks.bottom"
        @guide="guide = $event"
      />
      <PaneBands
        v-if="layout && showEdge('bottom')"
        edge="bottom"
        :pane-id="paneId"
        :layout="layout"
      />
      <DisplayDropZones
        v-if="dropZones"
        :zone="dropZones.zone"
        :current="dropZones.current"
        :float="floatDroppable"
        :release="dropZones.release"
      />
      <div
        v-if="guideStyle"
        class="pane-frame-guide"
        :style="guideStyle"
        aria-hidden="true"
        data-pane-frame-guide
      ></div>
    </div>
    <div v-else class="pane-frame-body">
      <slot />
    </div>
    <!-- ドロップ先のゾーン（縁/中央）表示（20260924-pane-dnd-split-move。design「振る舞いの詳細 >
         視覚フィードバック」AC4）。`.pane-frame-body`（端末）より後に置く理由は下の `.pane-frame-name`
         と同じ（z-index:auto は DOM 順で決まる）。 -->
    <div
      v-if="overZone"
      class="pane-frame-zone"
      :class="`pane-frame-zone-${overZone}`"
      aria-hidden="true"
    />
    <!-- `.pane-frame-body`（端末。DOM 順で後）より後に置く——z-index:auto の重なりは DOM 順で
         後のものが上に来るため、`.pane-frame-edge` の中に置くと端末の不透明な内容の下に隠れて
         見えなくなる（taskcheck が実際のスクリーンショットで発見。review.md 参照）。 -->
    <div
      v-if="modern && reserveNameSpace"
      class="pane-frame-header-drag"
      :class="{ 'pane-frame-header-dragging': isDragSource }"
      aria-hidden="true"
      @pointerdown="onNamePointerDown"
      @pointermove="onNamePointerMove"
      @pointerup="onNamePointerUp"
      @pointercancel="onNamePointerCancel"
      @lostpointercapture="onNamePointerCancel"
      @contextmenu="onContextMenu"
    />
    <span
      v-if="(showBorder && nameFits) || (showPaneButtons && !buttonsInRow)"
      class="pane-frame-name"
      :class="{
        'pane-frame-name-current': selected,
        'pane-frame-name-dragging': isDragSource,
        'pane-frame-name-floating': !buttonsInRow,
      }"
      :aria-hidden="modern ? undefined : 'true'"
      @pointerdown="onNamePointerDown"
      @pointermove="onNamePointerMove"
      @pointerup="onNamePointerUp"
      @pointercancel="onNamePointerCancel"
      @lostpointercapture="onNamePointerCancel"
      @contextmenu="onContextMenu"
      ><StateIcon
        v-if="modern && agentState"
        class="pane-frame-agent-state"
        :state="agentState"
        @pointerdown.stop
        @pointerup.stop
      />{{ paneName }}</span
    >
    <!-- 操作ボタン（モダンだけ）。名前の行があるときは、その右端（名前の後ろ。`.pane-frame-name` と同じ理由で端末より後ろに置く）。 -->
    <PaneActions
      v-if="showPaneButtons && buttonsInRow"
      variant="row"
      :show-split="showSplitButtons"
      :zoomed="zoomed"
      :selected="selected"
      :pane-label="paneLabel"
      :show-info="showInfoButton"
      :show-add-view="!presentationOnly"
      :show-menu="!presentationOnly"
      @menu="onMenuButton"
      @add-view="
        view?.openDialogWithContext({
          kind: 'addView',
          tabId: session!.panes.get(paneId)!.tabId,
          paneId,
        })
      "
      :info-open="infoOpen"
      :agent-actions="agentActions"
      :max-agent-actions="agentSlots"
      @agent="onAgentAction"
      @split="onSplit"
      @info="onInfo"
      @zoom="onZoom"
      @close="onClosePane"
    />
    <DragPreview
      v-if="isDragSource && dragPointer"
      v-bind="dragPointer"
      :label="paneName || '名前なしのペイン'"
      kind="ペイン"
    />
  </div>
</template>

<style scoped>
.pane-frame {
  position: relative;
  box-sizing: border-box;
  width: 100%;
  height: 100%;
}
/*
 * 枠の余白（太さは分割の境界〔`Splitter` の --soda-pane-gap〕と同じ。ふだんは背景と同じ色で、端末の外の縁に見える）は、
 * 辺ごとに決まるので script の `padStyle`（inline style）で当てる（20260926-pane-frame-auto-mode）。値そのもの（既定 4px）は
 * `App.vue` が `settings.paneFrameThickness` から配る CSS 変数で、届いていない場所は 4px にフォールバックする。
 *
 * legend（枠に埋め込む名前）のための上の余白（20260923-pane-name-dnd-swap。`padStyle` の paddingTop）。tab が1個で
 * tab バーが自動で隠れている（20260922-appearance-settings-rest）ときは、一番上の pane の外側に
 * 余白が無く、名前が画面の外まではみ出て切れる（screenshot を撮って実際に確認・修正した不具合）。
 * `.pane-frame-name` を `.pane-frame` の外へ一切はみ出させない設計にし、この余白の中に収める。
 * PTY の行数はこの内側の大きさから決まる（`ViewSync` が測る）ので、この余白を足した分だけ実際に
 * 行数が減る——見た目の整合を優先する意図的な副作用（`paneFrameThickness` の変更と同じ扱い）。
 */
.pane-frame-edge {
  position: absolute;
  inset: 0;
  cursor: context-menu;
  /* 画面の様式（20261008-ui-style）。モダンだけが値を定義する（クラシックは未定義＝角なし。画素が変わらない）。枠（選択の強調・薄い枠・ドロップ候補）の角。
   * 端末の箱（余白の内側）は切らない——枠は余白の外側にあり、端末の角は丸みの内側に収まる。 */
  /* 角は、すき間に合わせて抑える（細い 4px のすき間で 12px の丸みだと、端末の四角い角に重なる。倍率は `uiStyle.css` の 1 か所）。クラシックは、どちらも未定義＝ 0。 */
  border-radius: min(
    var(--soda-shape-pane-radius, 0px),
    calc(var(--soda-pane-gap, 4px) * var(--soda-shape-pane-radius-per-gap, 0))
  );
}
/* 強調はホバーではなく選択で起きる（20260920-ui-selection-visuals の AC4・AC5）。
 * `inset: 0` の絶対配置なので border は内側に収まり、余白（`padStyle`）の大きさは変わらない
 * ——外寸が変わると PTY の行・列が変わってしまう。 */
.pane-frame-edge-current {
  /* 選ばれている pane の枠はテーマごとに背景から 3:1 に寄せた色（20260921-theme-settings の decisions D15。dracula は今と同じ #44475a）。 */
  border: 2px solid var(--soda-pane-current, #44475a);
}
/*
 * 名前を legend 風に表示するときだけ、フォーカスの無い pane にも薄い枠を出す（herdr の見た目に
 * 寄せた。20260923-pane-name-dnd-swap の design D3・AC1・AC3）。**新しいテーマ変数は足さず**、
 * 既存の `--soda-menu-border` を `color-mix` で薄めるだけにする（17テーマぶんの値決め・
 * コントラスト検証を避ける）。フォーカス中は `.pane-frame-edge-current` の 2px の強調色をそのまま使う
 * （下の詳細度: `.pane-frame-edge-current.pane-frame-edge-named` が `.pane-frame-edge-named` 単体より
 * 詳細度が高いので、フォーカス中はこちらが勝つ）。
 */
.pane-frame-edge-named {
  /* 55% だと画面上でほぼ見えなかった（screenshot で確認）ので、視認できる強さまで上げた。 */
  border: 1px solid color-mix(in srgb, var(--soda-menu-border, #44475a) 80%, transparent);
}
.pane-frame-edge-current.pane-frame-edge-named {
  /* `border` の shorthand（`.pane-frame-edge-named`）が幅を 1px に戻してしまうため、幅も明示し直す
   * （screenshot で 1px になっていることを確認して修正）。 */
  border-width: 2px;
  border-color: var(--soda-pane-current, #44475a);
}
/* ドロップ候補（20260923-pane-name-dnd-swap）：ドラッグ中、ポインタの下にある pane を強調する。 */
.pane-frame-edge-drop-target {
  outline: 2px dashed var(--soda-accent, #8be9fd);
  outline-offset: -2px;
}
/*
 * ドロップ先のゾーン表示（20260924-pane-dnd-split-move。design「振る舞いの詳細 > 視覚フィードバック」
 * AC4）。縁は `paneDragZone.ts` の EDGE_RATIO（30%）と同じ割合の帯、中央はそれ以外の全域。
 * **下の `70%`（`.pane-frame-zone-top`等）は `EDGE_RATIO` の値と手動で同期している**——
 * `EDGE_RATIO` を変えたらここも合わせて直すこと（review 指摘 nit）。
 * `pointer-events: none`——このオーバーレイ自体が `elementFromPoint`/ドロップ判定の対象にならない
 * ようにする（`.pane-frame-name` の上に乗っても掴み手を妨げない）。
 * **中央（分割解除）だけ色を変える**（`--soda-error-fg` の赤系）——縁（分割。プロセスは失われない）
 * と違い、中央はドロップ先の pane のプロセスを実際に終了させる破壊的な操作なので、`swap`（常に
 * 安全）から置き換わったこの区別を見た目で伝える（decisions.md D4 の安全面の検討）。
 */
.pane-frame-zone {
  position: absolute;
  inset: 0;
  z-index: 30;
  pointer-events: none;
  background: color-mix(in srgb, var(--soda-accent, #8be9fd) 25%, transparent);
  border: 2px solid var(--soda-accent, #8be9fd);
  box-sizing: border-box;
}
.pane-frame-zone-top {
  bottom: 70%;
}
.pane-frame-zone-bottom {
  top: 70%;
}
.pane-frame-zone-left {
  right: 70%;
}
.pane-frame-zone-right {
  left: 70%;
}
.pane-frame-zone-center {
  background: color-mix(in srgb, var(--soda-error-fg, #ff5555) 25%, transparent);
  border-color: var(--soda-error-fg, #ff5555);
}
.pane-frame-edge:focus-visible {
  outline: 1px solid var(--soda-fg, #f8f8f2);
  outline-offset: -1px;
  background: var(--soda-menu-active-bg, #44475a);
}
/* 余白の無い辺がある pane（20260926-pane-frame-auto-mode。decisions D4）：端末に隠れる辺があるので、キーボードで枠に
 * フォーカスがある間だけ端末の上に内側の線を重ねる。線は疑似要素に描いてクリックを通す——枠そのものに
 * `pointer-events: none` を付けると、残った余白の押下・右クリックまで枠に届かなくなる（taskcheck T3）。 */
.pane-frame-edge-flush:focus-visible::after {
  content: "";
  position: absolute;
  inset: 0;
  /* xterm のスクロールバー（z-index: 11）より上、パネルのつまみ（22）・案内の線（25）より上（design「重なりの値」）。 */
  z-index: 26;
  outline: 2px solid var(--soda-fg, #f8f8f2);
  outline-offset: -2px;
  pointer-events: none;
}
/*
 * pane にエージェント名を表示する opt-in の設定（20260922-appearance-settings-rest。design「US4」・AC11）。
 * 20260923-pane-name-dnd-swap で、枠線に埋め込む legend 風の見た目に変更した（herdr の見た目に寄せた）。
 * `top: 0` ＋ `translateY(-50%)` で `.pane-frame-edge` の境界線の上に重ね、背景色（`--soda-bg`。
 * pane の外側の地色と同じ）で線を隠すことで「線に埋め込まれた」ように見せる。
 * ドラッグの掴み手にするため `pointer-events` は `auto`（以前は `none` だった。AC-I1・AC-I5 は
 * script 側の閾値判定で担保する——名前ラベルの上の単純なクリックは、枠を押したのと同じ
 * 「pane を選ぶ」動作にフォールバックする）。
 */
.pane-frame-name {
  position: absolute;
  /* `.pane-frame` の外へはみ出させない（`padStyle` が名前の分として確保した上の余白の中に収める。
   * tab バーが無く画面の一番上に pane が接しているときでも切れない）。 */
  top: var(--soda-shape-name-top, 0.15em);
  left: 0.6em;
  /* 右端に操作ボタンが並ぶとき（モダン）は、その分を引く。名前は、足りなければ省略記号で切れる。 */
  max-width: calc(100% - 1.2em - var(--soda-pane-actions-w, 0px));
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
  pointer-events: auto;
  cursor: grab;
  touch-action: none;
  /* ドラッグ中にテキストとして選択（ハイライト）されないようにする（review 指摘。
   * 掴み手そのものが文字列なので、`Sidebar.vue` の幅ドラッグの帯とは違い実害がある）。 */
  user-select: none;
  font-size: 0.75em;
  padding: 0 0.4em;
  background: var(--soda-bg, #1e1f29);
  color: color-mix(in srgb, var(--soda-menu-fg, #f8f8f2) 55%, transparent);
}
.pane-frame-name-floating {
  top: 4px;
  left: 6px;
  z-index: 19;
  max-width: max(24px, calc(100% - 12px - var(--soda-pane-actions-w, 0px)));
  height: 24px;
  line-height: 24px;
  background: var(--soda-menu-bg);
  box-shadow: inset 0 0 0 1px var(--soda-menu-border);
  opacity: 0;
  pointer-events: none;
}
.pane-frame:hover > .pane-frame-name-floating,
.pane-frame-name-floating.pane-frame-name-current,
.pane-frame-name-floating.pane-frame-name-dragging {
  opacity: 1;
  pointer-events: auto;
}
.pane-frame-name-current {
  /* herdr の見た目（NAME1 が太字の地の色）に合わせる。`--soda-pane-current` は枠線用に
   * 3:1（非テキストの WCAG コントラスト）で選ばれた色なので、文字色（4.5:1 が要る）には使わない。 */
  color: var(--soda-fg, #f8f8f2);
  font-weight: bold;
}
.pane-frame-name-dragging {
  cursor: grabbing;
}
.pane-frame-drag-source::after {
  content: "";
  position: absolute;
  inset: 0;
  border: 2px dashed var(--soda-accent, #8be9fd);
  border-radius: var(--soda-shape-pane-radius, 0px);
  pointer-events: none;
  z-index: 25;
}
.pane-frame-header-drag {
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  height: var(--soda-shape-name-h, 28px);
  cursor: grab;
  touch-action: none;
  user-select: none;
}
.pane-frame-header-dragging {
  cursor: grabbing;
}
.pane-frame-agent-state {
  margin-right: 0.4em;
  vertical-align: middle;
}
/* 枠（absolute）より後に描くよう relative にして、端末を枠の上に重ねる（中央の押下・右クリックは端末へ届く）。 */
.pane-frame-body {
  position: relative;
  width: 100%;
  height: 100%;
}
/* 表示の面があるとき（20261007-soda-extensions）: 帯（上）と、端末＋パネル（下）の縦の flex。葉（.pane-layout-leaf）の CSS には触らない。 */
.pane-frame-body-displays {
  display: flex;
  flex-direction: column;
}
.pane-frame-row {
  position: relative;
  flex: 1 1 auto;
  min-height: 0;
  display: flex;
}
/* 端末の領域（20261008-display-layout）。面の有無・置き場所に依らず、いつもある（葉の DOM の位置を変えない）。 */
.pane-frame-center {
  flex-direction: column;
  flex: 1 1 auto;
  min-width: 0;
  min-height: 0;
  position: relative;
  display: flex;
}
.pane-frame-main {
  flex: 1 1 auto;
  min-width: 0;
  min-height: 0;
  position: relative;
}
/* つまみをドラッグしている間の案内の線（幅は離すまで変えない）。位置と太さは `guideStyle`（本体の直下に、本体の箱を基準に置く）。 */
.pane-frame-guide {
  position: absolute;
  background: var(--soda-resize-line, #f8f8f2);
  pointer-events: none;
  z-index: 25;
}
/*
 * 浮いた窓の層（20261008-display-layout）。端末の領域の箱いっぱい（窓は、この箱の中だけ。外へ出ない）。窓のないところは、ポインタを端末へ通す（窓が `pointer-events: auto`）。
 * `z-index: 20` は、メニュー 1000・知らせ 950・pane を落とす場所の表示 30 より下。`isolation: isolate` で、中の窓の `z-index`（重なりの順）は外と比べられない。
 */
.pane-frame-floats {
  position: absolute;
  inset: 0;
  overflow: hidden;
  pointer-events: none;
  z-index: 20;
  isolation: isolate;
}
/* 操作ボタン（モダン。隅に重ねる版）は、この pane の端末の領域にポインタが載っている間だけ出す（選ばれている間・フォーカスは `PaneActions` の側）。 */
.pane-frame-center:hover > .pane-actions-corner {
  opacity: 1;
  --pane-actions-events: auto;
}
/* 枠（表示）に入力が届いている間は、端末を薄くする（カーソルも薄くなる）。 */
.pane-frame-main-dimmed {
  opacity: 0.55;
}
</style>
