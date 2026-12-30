import type { Pinia } from "pinia";
import { nextTick, ref, watch } from "vue";
import { describeParts, describeTarget, routesFor, shouldQueue, type NotifyKind, type QueuedNotification } from "@sodashitsu/client-core";
import { NotificationScreen, emptyNotificationView, sameNotice, type Notice, type NotificationPacket, type NotificationView } from "../../../../../src/notifications";
import { NotificationSummaries } from "../../../../../src/notification-summary";
import type { Client } from "../../../../../src/client";
import type { PaneStatus, UUID } from "../../../../../src/protocol";
import { useNotificationsStore, type HistoryEntry } from "../store/notifications.js";
import { useSessionStore } from "../store/session.js";
import { useSettingsStore } from "../store/settings.js";
import { useViewStore } from "../store/view.js";
import type { DesktopNotifierPort, DesktopPermission, SoundPort } from "./ports.js";

export interface NotificationControllerOptions {
  pinia:Pinia; client:Client; desktop:DesktopNotifierPort; sound:SoundPort;
  isPaneVisible:(paneId:string)=>boolean;
  openTarget:(notice:Notice,current:()=>boolean,fromDesktop?:boolean)=>Promise<boolean>;
  hasFocus?:()=>boolean; setTimeoutFn?:(fn:()=>void,ms:number)=>ReturnType<typeof setTimeout>; clearTimeoutFn?:(h:ReturnType<typeof setTimeout>)=>void;
}
const suffix:Record<NotifyKind,string>={blocked:"が入力待ちです",done:"が完了しました"};
const title:Record<NotifyKind,string>={blocked:"入力待ち",done:"完了"};
function hintMessage(settingsKey:string|null):string { const how=settingsKey===null?"設定":` ${settingsKey} `;return `エージェントの入力待ち・完了を、OS の通知でも受け取れますか？（後から${how}でも変えられます）`; }

export class NotificationController {
  readonly #opts:NotificationControllerOptions;
  readonly #screen:NotificationScreen;
  readonly #summaries:NotificationSummaries;
  readonly #pending=new Map<string,ReturnType<typeof setTimeout>>();
  readonly #os=new Map<string,{notice:Notice;timer:ReturnType<typeof setTimeout>;release:()=>void;show:()=>void}>();
  readonly #demand=new Map<string,number>();
  readonly summaryVersion=ref(0);
  #state:NotificationView=emptyNotificationView;
  #epoch=0; #connected=false; #remote=false; #baseline=false; #judged=new Set<string>();
  #agentBaseline=false; #seenCompletionSeq=new Map<string,number>(); #seenBlockedKey=new Set<string>();
  #summaryEnabled=false;
  #decisions:Promise<void>=Promise.resolve(); #move=0;
  constructor(opts:NotificationControllerOptions) {
    this.#opts=opts;
    this.#summaries=new NotificationSummaries(opts.client,()=>{this.summaryVersion.value++;for(const job of [...this.#os.values()]){const status=this.#summaries.status(job.notice);if(status==='stale')this.#cancelOs(job.notice.notice_id);else if(status==='ready'||status==='disabled'||status==='error')job.show();}});
    this.#screen=new NotificationScreen(opts.client,state=>this.#adopt(state));
    watch(()=>this.#settings.keymap.hintFor("settings"),()=>this.#refreshHintMessage());
    watch(()=>this.#store.externalChangeSeq,()=>this.#reconcile());
    watch(()=>this.#view.workspaceId,(workspaceId)=>{if(this.#connected&&this.#remote)this.#screen.select(workspaceId,this.#epoch,true);});
  }
  get #store(){return useNotificationsStore(this.#opts.pinia);}
  get #session(){return useSessionStore(this.#opts.pinia);}
  get #view(){return useViewStore(this.#opts.pinia);}
  get #settings(){return useSettingsStore(this.#opts.pinia);}
  onOpened(remote=false):void { this.#connected=true;this.#remote=remote;if(remote){this.#summaryEnabled=false;this.#screen.select(this.#view.workspaceId,++this.#epoch,true);}else{this.#screen.selectInbox(++this.#epoch,true);} }
  onClosed():void { const wasRemote=this.#remote;this.#connected=false;this.#remote=false;++this.#epoch;++this.#move;if(wasRemote)this.#screen.select(null,this.#epoch,false);else this.#screen.selectInbox(this.#epoch,false);this.#clearRoutes();this.#summaries.reset(); }
  resetForMachineSwitch():void { this.onClosed();this.#baseline=false;this.#judged.clear();this.#agentBaseline=false;this.#seenCompletionSeq.clear();this.#seenBlockedKey.clear();this.#recentLocal.clear();this.#store.reconcileHistory(()=>false); }
  #recentLocal=new Map<string,number>();
  observeAgentDisplay(panes:Iterable<{id:string;agent?:{instanceId:string;kind:string;state:string;since:number;completionSeq:number;serverSeenSeq?:number}|null}>):void {
    const list=[...panes];
    const withAgent=list.filter((p):p is {id:string;agent:NonNullable<typeof p.agent>}=>Boolean(p.agent));
    if(!this.#agentBaseline){
      for(const p of withAgent){
        this.#seenCompletionSeq.set(p.id,p.agent.completionSeq);
        if(p.agent.state==='blocked')this.#seenBlockedKey.add(`blocked:${p.agent.instanceId}:${p.agent.since}`);
      }
      this.#agentBaseline=true;
      return;
    }
    for(const p of withAgent){
      const ag=p.agent;
      const prevSeq=this.#seenCompletionSeq.get(p.id);
      this.#seenCompletionSeq.set(p.id,ag.completionSeq);
      const completed =
        (prevSeq!==undefined && ag.completionSeq>prevSeq) ||
        (prevSeq===undefined && ag.completionSeq>0 && ag.completionSeq>(ag.serverSeenSeq??0));
      if(completed){
        const hasServerNotice=this.#state.live.some(n=>n.pane_id===p.id && n.kind==='completed');
        if(!hasServerNotice){
          void this.#deliverLocalAgentNotice(p.id,'done',`local:done:${ag.instanceId}:${ag.completionSeq}`);
        }
      }
      if(ag.state==='blocked'){
        const blkKey=`blocked:${ag.instanceId}:${ag.since}`;
        if(!this.#seenBlockedKey.has(blkKey)){
          this.#seenBlockedKey.add(blkKey);
          const hasServerNotice=this.#state.live.some(n=>n.pane_id===p.id && n.kind==='waiting');
          if(!hasServerNotice){
            void this.#deliverLocalAgentNotice(p.id,'blocked',`local:${blkKey}`);
          }
        }
      }
    }
  }
  #jumpToPane(paneId:string):void {
    const pane=this.#session.panes.get(paneId);
    if(!pane)return;
    const tab=this.#session.tabs.get(pane.tabId);
    this.#view.setScreen('base');
    if(tab){
      this.#view.selectWorkspace(tab.workspaceId);
      this.#view.tabId=tab.id;
    }
    this.#view.focusPane(paneId);
    try { window.focus(); } catch {}
  }
  async #deliverLocalAgentNotice(paneId:string,kind:NotifyKind,key:string):Promise<void> {
    if(this.#judged.has(key))return;
    this.#judged.add(key);
    this.#recentLocal.set(`${paneId}:${kind}`,Date.now());
    this.#armHint();
    await nextTick();
    const audience={windowFocused:(this.#opts.hasFocus??(()=>document.hasFocus()))(),paneVisible:this.#opts.isPaneVisible(paneId)};
    if(!shouldQueue(audience))return;
    const store=this.#store,label=describeTarget({panes:this.#session.panes,tabs:this.#session.tabs,workspaces:this.#session.workspaces},paneId),routes=routesFor(audience,store.prefs);
    const toastId=routes.toast?this.#view.toast(`${label}${suffix[kind]}`,{kind:'sticky',notification:{paneId,key},actions:[{label:'移動',run:()=>{this.#drop(key);this.#jumpToPane(paneId);}}]}):null;
    const q:QueuedNotification={key,kind,paneId,label,at:Date.now(),toastId};
    for(const old of store.push(q)){this.#cleanup(old);}
    if(routes.desktop&&store.desktopUsable&&this.#opts.desktop.permission()==='granted'){
      const parts=describeParts({panes:this.#session.panes,tabs:this.#session.tabs,workspaces:this.#session.workspaces},paneId);
      if(!this.#opts.desktop.show({title:`${title[kind]}: ${parts.paneName}`,body:parts.place,tag:paneId,onClick:()=>{this.#drop(key);this.#jumpToPane(paneId);}}))store.desktopUsable=false;
    }
    if(routes.sound){
      const result=this.#opts.sound.play(kind);
      if(result==='unsupported')store.soundUsable=false;
      else {store.soundBlocked=result==='blocked';if(result==='blocked')this.#unlockSound();}
    }
  }
  onPacket(packet:NotificationPacket):void {this.#screen.receive(packet);}
  summarySettings(revision:UUID|null|undefined,enabled:boolean):void {this.#summaryEnabled=enabled&&revision!==undefined;this.#summaries.setRevision(revision,enabled);this.#updateDemand();}
  sourceChanged(watchId:UUID):void {this.#summaries.sourceChanged(watchId);}
  paneStatus(pane:UUID,status:Pick<PaneStatus,'run_id'>|null):void {this.#summaries.observeStatus(pane,status);}
  #actionable(n:Notice):boolean {return this.#connected&&this.#screen.canOpen(n);}
  #notice(id:string):Notice|undefined {return this.#state.live.find(n=>n.notice_id===id);}
  #kind(n:Notice):NotifyKind{return n.kind==='waiting'?'blocked':'done';}
  #label(n:Notice):string{return describeTarget({panes:this.#session.panes,tabs:this.#session.tabs,workspaces:this.#session.workspaces},n.pane_id);}
  #adopt(state:NotificationView):void {
    this.#state=state; if(state.phase!=='ready')return;
    const currentIds=new Set(state.live.map(n=>n.notice_id));
    for(const id of this.#judged)if(!id.startsWith('local:') && !currentIds.has(id))this.#judged.delete(id);
    const actionable=[...state.waiting,...state.deferred];
    for(const q of [...this.#store.queue]) if(!q.key.startsWith('local:') && !actionable.some(n=>n.notice_id===q.key))this.#drop(q.key);
    for(const [id,timer] of this.#pending) if(!state.waiting.some(n=>n.notice_id===id)){(this.#opts.clearTimeoutFn??clearTimeout)(timer);this.#pending.delete(id);}
    for(const [id,job] of this.#os) if(!actionable.some(n=>sameNotice(n,job.notice)))this.#cancelOs(id);
    this.#reconcile();
    for(const n of state.deferred){this.#judged.add(n.notice_id);for(const q of this.#store.removeKey(n.notice_id))this.#cleanup(q);if(!this.#store.history.some(h=>sameNotice(h.notice,n)))this.#history(n,'dismissed');}
    if(!this.#baseline){for(const n of state.live)this.#judged.add(n.notice_id);this.#baseline=true;}
    else for(const n of state.waiting)this.#consider(n);
    this.#updateDemand();
  }
  #consider(n:Notice):void {
    if(this.#judged.has(n.notice_id))return;this.#judged.add(n.notice_id);
    const localAt=this.#recentLocal.get(`${n.pane_id}:${this.#kind(n)}`);
    if(localAt!==undefined && Date.now()-localAt<5000)return;
    this.#armHint();
    const epoch=this.#epoch;
    const send=()=>{this.#pending.delete(n.notice_id);void this.#deliverAfterTick(n,epoch);};
    if(n.kind==='waiting')this.#pending.set(n.notice_id,(this.#opts.setTimeoutFn??setTimeout)(send,1000));else send();
  }
  async #deliverAfterTick(n:Notice,epoch:number):Promise<void> {
    await nextTick(); if(epoch!==this.#epoch||!this.#state.waiting.some(row=>sameNotice(row,n))||!this.#actionable(n))return;
    const audience={windowFocused:(this.#opts.hasFocus??(()=>document.hasFocus()))(),paneVisible:this.#opts.isPaneVisible(n.pane_id)};
    if(!shouldQueue(audience))return;
    const store=this.#store,kind=this.#kind(n),key=n.notice_id,label=this.#label(n),routes=routesFor(audience,store.prefs);
    store.removeHistoryPane(n.pane_id);
    const toastId=routes.toast?this.#view.toast(`${label}${suffix[kind]}`,{kind:'sticky',notification:{paneId:n.pane_id,key},actions:[{label:'移動',run:()=>this.focusNotification(key)}]}):null;
    const q:QueuedNotification={key,kind,paneId:n.pane_id,label,at:n.occurred_at??Date.now(),toastId};
    for(const old of store.push(q)){this.#cleanup(old);if(old.paneId!==n.pane_id){const notice=this.#notice(old.key);if(notice)this.#history(notice,'evicted');}}
    if(toastId===null)this.#history(n,'no-toast');
    if(routes.desktop&&store.desktopUsable&&this.#opts.desktop.permission()==='granted')this.#desktop(n,kind);
    if(routes.sound){const result=this.#opts.sound.play(kind);if(result==='unsupported')store.soundUsable=false;else {store.soundBlocked=result==='blocked';if(result==='blocked')this.#unlockSound();}}
  }
  #desktop(n:Notice,kind:NotifyKind):void {
    this.#cancelOs(n.notice_id);const epoch=this.#epoch,release=this.retainSummary(n.notice_id);
    const show=()=>{const job=this.#os.get(n.notice_id);if(!job)return;const headline=this.#summaries.get(n);this.#os.delete(n.notice_id);(this.#opts.clearTimeoutFn??clearTimeout)(job.timer);release();
      const audience={windowFocused:(this.#opts.hasFocus??(()=>document.hasFocus()))(),paneVisible:this.#opts.isPaneVisible(n.pane_id)};
      if(epoch!==this.#epoch||!this.#actionable(n)||!routesFor(audience,this.#store.prefs).desktop||this.#opts.desktop.permission()!=='granted')return;
      const parts=describeParts({panes:this.#session.panes,tabs:this.#session.tabs,workspaces:this.#session.workspaces},n.pane_id);
      if(!this.#opts.desktop.show({title:`${title[kind]}: ${parts.paneName}`,body:headline?`${headline}\n${parts.place}`:parts.place,tag:n.pane_id,onClick:()=>this.#focus(n,true)}))this.#store.desktopUsable=false;
    };
    const timer=(this.#opts.setTimeoutFn??setTimeout)(show,15000);this.#os.set(n.notice_id,{notice:n,timer,release,show});
    if(!this.#summaryEnabled||this.#summaries.status(n)==='disabled')show();
  }
  #cancelOs(id:string):void {const job=this.#os.get(id);if(!job)return;this.#os.delete(id);(this.#opts.clearTimeoutFn??clearTimeout)(job.timer);job.release();this.#opts.desktop.closeByTag(job.notice.pane_id);}
  retainSummary(id:string):()=>void {this.#demand.set(id,(this.#demand.get(id)??0)+1);this.#updateDemand();let done=false;return ()=>{if(done)return;done=true;const n=(this.#demand.get(id)??1)-1;if(n<=0)this.#demand.delete(id);else this.#demand.set(id,n);this.#updateDemand();};}
  summaryText(id:string):string|undefined {void this.summaryVersion.value;const n=this.#notice(id);return n?this.#summaries.get(n):undefined;}
  #updateDemand():void {this.#summaries.update(this.#remote?[]:[...this.#demand.keys()].map(id=>this.#notice(id)).filter((n):n is Notice=>!!n&&this.#actionable(n)),true);}
  #history(n:Notice,reason:HistoryEntry['reason']):void {if(!this.#actionable(n))return;this.#store.addHistory({key:n.notice_id,kind:this.#kind(n),paneId:n.pane_id,label:this.#label(n),at:n.occurred_at??Date.now(),reason,notice:n});}
  #reconcile():void {if(this.#state.phase!=='ready')return;const live=[...this.#state.waiting,...this.#state.deferred];this.#store.reconcileHistory(n=>live.some(v=>sameNotice(v,n)));}
  #cleanup(q:QueuedNotification):void {if(q.toastId!==null)this.#view.dismissToast(q.toastId);this.#opts.desktop.closeByTag(q.paneId);this.#cancelOs(q.key);}
  #drop(id:string):void {for(const q of this.#store.removeKey(id))this.#cleanup(q);this.#store.removeHistory(id);}
  #clearRoutes():void {for(const t of this.#pending.values())(this.#opts.clearTimeoutFn??clearTimeout)(t);this.#pending.clear();for(const id of [...this.#os.keys()])this.#cancelOs(id);for(const q of [...this.#store.queue])this.#cleanup(q);for(const q of [...this.#store.queue])this.#store.removeKey(q.key);}
  #decide(n:Notice,status:'deferred'|'resolved'):Promise<boolean> {
    const epoch=this.#epoch;
    const work=async()=>{if(epoch!==this.#epoch||!this.#actionable(n))return false;const receipt=await this.#screen.decide(n,status);if(epoch!==this.#epoch)return false;
      if(!receipt||!sameNotice(receipt.record,n)||(receipt.record.status!==status && !(status==='deferred'&&receipt.record.status==='resolved'))){if(this.#state.feedback)this.#view.toast('通知の更新結果を確認できませんでした');return false;}
      this.#drop(n.notice_id);
      if(receipt.record.status==='deferred'&&this.#state.deferred.some(v=>sameNotice(v,n)))this.#history(n,'dismissed');
      return true;
    };const result=this.#decisions.then(work,work);this.#decisions=result.then(()=>{},()=>{});return result;
  }
  syncToasts():void {const alive=new Set(this.#view.toasts.map(t=>t.id));for(const q of this.#store.queue)if(q.toastId!==null&&!alive.has(q.toastId)){q.toastId=null;this.#cancelOs(q.key);this.#opts.desktop.closeByTag(q.paneId);const n=this.#notice(q.key);if(n)void this.#decide(n,'deferred');}this.#syncHint();}
  async focusHistoryEntry(id:string):Promise<boolean> {const n=this.#notice(id);return n?this.#focus(n):false;}
  dismissHistoryEntry(id:string):Promise<boolean> {const n=this.#notice(id);return n?this.#decide(n,'resolved'):Promise.resolve(false);}
  clearHistory():void {for(const row of [...this.#store.history]){const n=this.#notice(row.key);if(n)void this.#decide(n,'resolved');}}
  focusNotification(id:string):void {
    if(id.startsWith('local:')){const q=this.#store.queue.find(item=>item.key===id);this.#drop(id);if(q)this.#jumpToPane(q.paneId);return;}
    const n=this.#notice(id);if(n)void this.#focus(n);
  }
  focusNext():void {let skipped=false;while(this.#state.phase==='ready'&&this.#store.queue.length&&!this.#store.queue[0]!.key.startsWith('local:')&&!this.#notice(this.#store.queue[0]!.key)){this.#drop(this.#store.queue[0]!.key);skipped=true;}if(skipped)this.#view.toast('知らせの対象はすでに閉じられていました。');const q=this.#store.queue[0];if(!q){if(!skipped)this.#view.toast('未処理の知らせはありません。');return;}this.focusNotification(q.key);}
  async #focus(n:Notice,fromDesktop=false):Promise<boolean> {const epoch=this.#epoch,move=++this.#move;const current=()=>epoch===this.#epoch&&move===this.#move&&this.#actionable(n);if(!current())return false;
    let success=false;try{success=await this.#opts.openTarget(n,current,fromDesktop);}catch{}if(!success||!current()){if(current())this.#view.toast('知らせの対象はすでに閉じられていました。');return false;}return this.#decide(n,'resolved');}
  #armHint(): void {
    const store = this.#store;
    if (store.hintDone) return;
    if (!store.hintPending) store.setHintPending(true);
    if ((this.#opts.hasFocus ?? (() => document.hasFocus()))()) this.showHintIfDue();
  }

  /** ウィンドウにフォーカスが戻ったとき（`main.ts` が `window` の `focus` に繋ぐ）。 */
  showHintIfDue(): void {
    const store = this.#store;
    if (store.hintDone || !store.hintPending) return;
    // **重ねない**。持たないと、押さずに放置したままフォーカスのたびに 1 枚ずつ増える（`sticky` なので消えない）。
    if (store.hintToastId != null && this.#view.toasts.some((t) => t.id === store.hintToastId)) return;

    store.hintToastId = this.#view.toast(hintMessage(this.#settings.keymap.hintFor("settings")), {
      kind: "sticky",
      wrap: true, // 問いかけ＋ボタン 2 つ。畳むと狭い画面で読めない
      actions: [
        { label: "許可する", run: () => void this.#acceptHint() },
        { label: "あとで", run: () => this.#consumeHint() },
      ],
    });
  }

  /** 出ている案内の文を、現在の割り当てで書き直す（出ていなければ何もしない）。 */
  #refreshHintMessage(): void {
    const id = this.#store.hintToastId;
    if (id == null) return;
    const toast = this.#view.toasts.find((t) => t.id === id);
    if (toast !== undefined) toast.message = hintMessage(this.#settings.keymap.hintFor("settings"));
  }

  /** 案内が（ボタンでも本体のクリックでも）消えたら消費する。`syncToasts` から呼ぶ。 */
  #syncHint(): void {
    const store = this.#store;
    if (store.hintToastId == null) return;
    if (this.#view.toasts.some((t) => t.id === store.hintToastId)) return;
    // 消したのは「いまは要らない」という反応——次のフォーカスでまた出すのは催促になる。
    this.#consumeHint();
  }

  async #acceptHint(): Promise<void> {
    // **どちらも利用者の操作の中**（AC7・自動再生の解除）。
    this.#unlockSound();
    const p = await this.#opts.desktop.request();
    if (p === "granted") this.#store.setPrefs({ desktop: true });
    this.#consumeHint();
  }

  #consumeHint(): void {
    const store = this.#store;
    store.setHintDone(true);
    store.setHintPending(false);
    if (store.hintToastId != null) this.#view.dismissToast(store.hintToastId);
    store.hintToastId = null;
  }

  /**
   * 案内に答えた扱いにする（20260926-settings-onboarding の AC9）。はじめの案内を確定したとき——通知の選択は済んでいるので、
   * 同じことを問う案内をあとから出さない。出ていれば消す。
   */
  markHintAnswered(): void {
    this.#consumeHint();
  }

  /** 設定ダイアログが許可の状態を出すために引く（AC8・AC12）。 */
  desktopPermission(): DesktopPermission {
    return this.#opts.desktop.permission();
  }

  /** **利用者の操作から呼ぶこと**（AC7）。設定で `default` の切り替えを押したときだけ。 */
  requestDesktopPermission(): Promise<DesktopPermission> {
    return this.#opts.desktop.request();
  }

  /** 設定で音を「入」にした瞬間＝利用者の操作なので、ここで自動再生を解除しておく。 */
  unlockSound(): void {
    this.#unlockSound();
  }

  /**
   * **利用者が画面のどこかを操作した**（`main.ts` が `pointerdown`・`pointerup`・`keydown` に繋ぐ）。
   * **`pointerup` を落とさない**——タッチとペンは `pointerdown` では活性化しない（理由は `main.ts` 側）。
   *
   * 自動再生の制限は**ページを読み込むたびに**掛かり直すので、設定を「入」にした操作は
   * 読み込み直した後には効かない。ここが無いと、**読み込み直してから何も操作しないうちに
   * 最初の知らせが来た利用者**は、設定を入れ直すまで永久に鳴らないのに、設定の注記は
   * 「どこかを押すと鳴るようになります」と言う（PR レビュー（人間）の指摘）。
   *
   * **「切」の人の操作では `AudioContext` を作らない**——鳴らすつもりが無い利用者に
   * 音の資源を持たせない。「入」にした瞬間は `unlockSound` が別に解除する。
   */
  noteUserGesture(): void {
    if (!this.#store.prefs.sound) return;
    this.#unlockSound(); // 既に `running` なら `ToneSound` 側で素通りする
  }

  /**
   * **解除の唯一の出口**。解除できたら「鳴らせませんでした」の印を下ろす。
   *
   * 下ろさないと、**解除できているのに設定は「どこかを押すと鳴るようになります」と言い続ける**
   * ——設定を開くには押す（`prefix+s` でもメニューでも）必要があるので、**開いた時点では必ず解除済み**。
   * 利用者は「押しても変わらない」と見て、設定を入れ直す元の行動に戻ってしまう（タスク点検 T24 の指摘）。
   */
  #unlockSound(): void {
    void this.#opts.sound
      .unlock()
      .then((ok) => {
        if (ok) this.#store.soundBlocked = false;
      })
      .catch(() => undefined); // 契約上 reject しないが、握らないと差し替えた実装で未処理の拒否になる
  }

}
