import { defineStore } from "pinia";
import { computed, onScopeDispose, ref } from "vue";
import {
  enqueue as enqueuePure,
  loadNotifyPrefs as loadNotifyPrefsValue,
  removeByKey as removeByKeyPure,
  removeByPane as removeByPanePure,
  type NotifyKey,
  type NotifyPrefs,
  type QueuedNotification,
} from "@sodashitsu/client-core";
import { readPrefs, writePrefs } from "./view.js";
import type { Notice } from "../../../../../src/notifications";
import { integer, object, uuid } from "../../../../../src/protocol";
export interface HistoryEntry { key:string; kind:"blocked"|"done"; paneId:string; label:string; at:number; reason:"dismissed"|"evicted"|"no-toast"; notice:Notice }
const RETENTION=7*24*60*60*1000;
function normalize(list:HistoryEntry[], now:number):HistoryEntry[] {
  const ids=new Set<string>(), panes=new Set<string>();
  return list.filter(e=>now-e.at<=RETENTION).sort((a,b)=>b.at-a.at).filter(e=>{if(ids.has(e.key)||panes.has(e.paneId))return false;ids.add(e.key);panes.add(e.paneId);return true;}).slice(0,50).reverse();
}
function decodeHistory(raw:unknown):HistoryEntry[] {
  if(!Array.isArray(raw))return [];
  const out:HistoryEntry[]=[];
  for(const value of raw.slice(0,512)) try {
    const row=object(value,['key','kind','paneId','label','at','reason','notice']);
    const input=row.notice as Record<string,unknown>;const hasTime=!!input&&Object.hasOwn(input,'occurred_at');
    const n=object(input,hasTime?['workspace_id','pane_id','run_id','notice_id','kind','occurred_at']:['workspace_id','pane_id','run_id','notice_id','kind']);
    if(n.kind!=='waiting'&&n.kind!=='completed'||n.kind==='completed'&&!hasTime)continue;
    const notice:Notice={workspace_id:uuid(n.workspace_id),pane_id:uuid(n.pane_id),run_id:uuid(n.run_id),notice_id:uuid(n.notice_id),kind:n.kind,...(hasTime?{occurred_at:integer(n.occurred_at,0,Number.MAX_SAFE_INTEGER)}:{})};
    if(row.key!==notice.notice_id||row.paneId!==notice.pane_id||row.kind!==(notice.kind==='waiting'?'blocked':'done')||typeof row.label!=='string'||row.label.length>16384||!['dismissed','evicted','no-toast'].includes(String(row.reason)))continue;
    out.push({key:notice.notice_id,paneId:notice.pane_id,kind:notice.kind==='waiting'?'blocked':'done',label:row.label,at:integer(row.at,0,Number.MAX_SAFE_INTEGER),reason:row.reason as HistoryEntry['reason'],notice});
  } catch { /* Ignore malformed local storage. */ }
  return normalize(out,Date.now());
}

/**
 * 通知の状態（20260920-agent-notifications の design 概要）。
 * **純粋な規則は `notify/policy.ts`**、**ブラウザ API は `notify/*Port` の実装**、
 * **ここは状態だけ**——3 つを混ぜない。
 */

/** 保存された通知の設定を読む（値ごとに既定へ落とす）。`raw` は `soda.prefs.v1` の `notify`（省略時は読む。サーバから受けた値の反映は渡す。20260927-cli-mode）。 */
export function loadNotifyPrefs(raw: unknown = readPrefs()["notify"]): NotifyPrefs {
  return loadNotifyPrefsValue(raw); // 正規化は client-core（端末版と同じ規則）
}

/**
 * 応答せずに閉じた知らせの履歴の保存先（20261005-notify-bell の design・decisions D2）。**このブラウザの localStorage だけ**（サーバの共有の設定へは載せない）——
 * pane・エージェントの id はマシンごとに衝突し、「閉じた」はこのブラウザでの操作だから。値は `{ [マシンの scope]: HistoryEntry[] }`（`seen.ts` の `seenKeyFor` と同じ scope）。
 */
export const NOTIFY_HISTORY_STORAGE_KEY = "soda.native.notificationHistory.v2";

function readHistoryMap(): Record<string, unknown> {
  try {
    const raw = localStorage.getItem(NOTIFY_HISTORY_STORAGE_KEY);
    if (!raw) return {};
    const parsed: unknown = JSON.parse(raw);
    return parsed && typeof parsed === "object" && !Array.isArray(parsed) ? (parsed as Record<string, unknown>) : {};
  } catch {
    return {}; // 読めない・壊れている環境でも空の履歴で動く
  }
}

function loadHistory(scope: string): HistoryEntry[] {
  return decodeHistory(readHistoryMap()[scope]);
}

function saveHistory(scope: string, list: readonly HistoryEntry[]): void {
  try {
    const map = readHistoryMap();
    if (list.length === 0) delete map[scope];
    else map[scope] = list;
    localStorage.setItem(NOTIFY_HISTORY_STORAGE_KEY, JSON.stringify(map));
  } catch {
    // 保存できなくても致命的ではない（この画面の間だけ残る＝メモリだけで動く）。
  }
}

function loadFlag(key: string): boolean {
  return readPrefs()[key] === true;
}

export const useNotificationsStore = defineStore("notifications", () => {
  const prefs = ref<NotifyPrefs>(loadNotifyPrefs());

  /** 未処理の知らせ（`prefix+o` の行き先）。**最大 8 件**（`policy.MAX_QUEUED`）。 */
  const queue = ref<QueuedNotification[]>([]);

  /** 案内（AC5）。`pending` は「最初の出来事を判定した」印で、**出したかどうかではない**。 */
  const hintPending = ref(loadFlag("notifyHintPending"));
  const hintDone = ref(loadFlag("notifyHintDone"));
  /** いま出している案内のトーストの id。**重ねないための印**（無いとフォーカスのたびに増える）。 */
  const hintToastId = ref<number | null>(null);

  /** この環境で OS 通知を出せるか。Android Chrome は `new Notification()` が throw するので**出してみるまで分からない**。 */
  const desktopUsable = ref(true);
  /**
   * **いま音を鳴らせない状態か**（AC13。自動再生の制限に掛かっている）。
   * 立てるのは鳴らせなかった知らせ、下ろすのは**鳴った時点と、解除できた時点**
   * （`NotificationController.#unlockSound()`。D12）——「直近の再生の結果」ではない。
   * 下ろす側を再生だけにすると、**解除できているのに設定が「押せば鳴る」と言い続ける**。
   */
  const soundBlocked = ref(false);
  /** この環境で音を鳴らせるか（`AudioContext` が無い／作れない）。**一度立てたら下ろさない**（環境の性質）。 */
  const soundUsable = ref(true);

  const queueLength = computed(() => queue.value.length);

  /**
   * **応答せずに閉じた知らせの履歴**（追加順＝古い→新しい。**いまのマシンの scope の分だけ**）。待ち行列（`queue`）とは別の置き場で、ベルの件数はこちらだけを数える。
   * 同じ pane につき最新の 1 件・50 件・7 日を保ち、解消はcurrent Noticeの照合で決める。
   */
  const historyScope = ref("local");
  const history = ref<HistoryEntry[]>(loadHistory("local"));
  const historyCount = computed(() => history.value.length);

  function setHistory(next: HistoryEntry[]): void {
    history.value = next;
    saveHistory(historyScope.value, next);
  }

  /** 1 件足す（同じ pane の古いものは置き換わる）。 */
  function addHistory(entry: HistoryEntry): void {
    setHistory(normalize([...history.value.filter(e=>e.paneId!==entry.paneId&&e.key!==entry.key),entry],Date.now()));
  }

  /** 鍵で外す。外した件があれば `true`。 */
  function removeHistory(key: string): boolean {
    const next = history.value.filter(e=>e.key!==key);
    if (next.length === history.value.length) return false;
    setHistory(next);
    return true;
  }

  function removeHistoryPane(paneId: string): void {
    const next = history.value.filter(e=>e.paneId!==paneId);
    if (next.length !== history.value.length) setHistory(next);
  }

  function clearHistory(): void {
    if (history.value.length > 0) setHistory([]);
  }

  function reconcileHistory(valid: (notice: Notice) => boolean, now: number = Date.now()): void {
    const next=normalize(history.value.filter(e=>valid(e.notice)),now);
    if(JSON.stringify(next)!==JSON.stringify(history.value))setHistory(next);
  }
  function pruneExpiredHistory(now: number = Date.now()): void {
    const next=normalize(history.value,now);
    if(JSON.stringify(next)!==JSON.stringify(history.value))setHistory(next);
  }

  /**
   * **同じマシンの別タブ（ウィンドウ）が履歴を書き換えた**印。`storage` イベントはほかのタブの書き込みにだけ発火する（自分の書き込みでは発火しない＝自己ループしない）。
   * 変わったのが**いまのマシンの scope の分**のときだけ読み直し、この値を進める——`NotificationController` が見て、いまの状態（pane・エージェント）と突き合わせて解消済みを掃除する。
   */
  const externalChangeSeq = ref(0);
  function onStorage(e: StorageEvent): void {
    if (e.key !== null && e.key !== NOTIFY_HISTORY_STORAGE_KEY) return;
    const next = loadHistory(historyScope.value);
    if (JSON.stringify(next) === JSON.stringify(history.value)) return; // 他のマシンの分だけが変わった（反映しない）
    history.value = next;
    externalChangeSeq.value++;
  }
  if (typeof window !== "undefined") {
    window.addEventListener("storage", onStorage);
    onScopeDispose(() => window.removeEventListener("storage", onStorage)); // pinia を止めた（テスト）ときに購読を外す
  }

  /** マシンの切り替え（`main.ts` の `setSeenScope` と同じ契機）。切り替え先の履歴を読み込む。**掃除は切り替え先の最初のスナップショット**で行う。 */
  function setHistoryScope(scope: string): void {
    if (scope === historyScope.value) return;
    historyScope.value = scope;
    history.value = loadHistory(scope);
  }

  function setPrefs(patch: Partial<NotifyPrefs>): void {
    prefs.value = { ...prefs.value, ...patch };
    writePrefs({ notify: { ...prefs.value } });
  }

  /** 1 件積む。**押し出された／置き換えられた件を返す**（呼ぶ側が片付ける。戻り値を捨てない）。 */
  function push(entry: QueuedNotification): QueuedNotification[] {
    const r = enqueuePure(queue.value, entry);
    queue.value = r.queue;
    return r.removed;
  }

  function removeKey(key: NotifyKey): QueuedNotification[] {
    const r = removeByKeyPure(queue.value, key);
    queue.value = r.queue;
    return r.removed;
  }

  function removePane(paneId: string): QueuedNotification[] {
    const r = removeByPanePure(queue.value, paneId);
    queue.value = r.queue;
    return r.removed;
  }

  /** トーストが（利用者の操作などで）消えた件を待ち行列から外す。**`dismissToast` は呼ばない**（再入を避ける）。 */
  function dropMissingToasts(aliveToastIds: ReadonlySet<number>): QueuedNotification[] {
    const gone = queue.value.filter((q) => q.toastId != null && !aliveToastIds.has(q.toastId));
    if (gone.length > 0) queue.value = queue.value.filter((q) => q.toastId == null || aliveToastIds.has(q.toastId));
    return gone;
  }

  function setHintPending(v: boolean): void {
    hintPending.value = v;
    writePrefs({ notifyHintPending: v });
  }

  function setHintDone(v: boolean): void {
    hintDone.value = v;
    writePrefs({ notifyHintDone: v });
  }

  return {
    prefs,
    queue,
    queueLength,
    history,
    historyScope,
    historyCount,
    addHistory,
    removeHistory,
    removeHistoryPane,
    clearHistory,
    reconcileHistory,
    pruneExpiredHistory,
    externalChangeSeq,
    setHistoryScope,
    hintPending,
    hintDone,
    hintToastId,
    desktopUsable,
    soundBlocked,
    soundUsable,
    setPrefs,
    push,
    removeKey,
    removePane,
    dropMissingToasts,
    setHintPending,
    setHintDone,
  };
});
