import { Terminal } from "@xterm/xterm";
import { TERMINAL_FONT_FAMILY } from "./terminalFonts.js";
import type { ServerEvent } from "@sodashitsu/protocol";
import type { ITerminalAddon, ITerminalOptions, ITheme } from "@xterm/xterm";
import { SerializeAddon } from "@xterm/addon-serialize";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { SearchAddon } from "@xterm/addon-search";
import type { KeyInputController } from "../keys/KeyInputController.js";
import type { AuxiliaryConnection, ConnectionPort, TerminalSinkPort } from "@sodashitsu/client-core";
import { installQueryFilter } from "./QueryFilter.js";
import { createImageAddon } from "./imageAddon.js";
import { RendererPool } from "./RendererPool.js";
import { MouseBridge } from "./MouseBridge.js";
import { XtermCopyTarget, type CopyTarget } from "./CopyTarget.js";
import { toXtermTheme } from "./theme.js";
import { imageFromDataTransfer } from "./clipboard.js";

/** xterm.js がマウスの報告やホイールの変換を出すイベント（`markPointer` の対象。D99）。 */
const POINTER_EVENT_TYPES = ["mousedown", "mouseup", "mousemove", "wheel", "pointerdown", "pointerup", "pointermove"] as const;

export type TerminalMirror = TerminalSinkPort & { setTheme?(theme: ITheme): void; refreshFonts?(): void };

export interface TermEntry {
  paneId: string;
  term: Terminal;
  serialize: SerializeAddon;
  /**
   * 作ったときの scrollback の行数（`getScrollbackLines` を省いたときは `undefined`＝xterm.js の既定）。
   * **購読（`ViewSync`）はこの値を使う**——利用者が途中で設定を変えても、xterm の容量と SNAPSHOT に求める行数を
   * 食い違わせない（20260921-herdr-settings-gaps の D6）。
   */
  scrollback: number | undefined;
  element: HTMLElement;
  webgl: boolean;
  lastUsed: number;
  copy: CopyTarget;
}

export interface TerminalRegistryOptions {
  /** LRU の容量（デスクトップ 24・モバイル 2。D28・D60）。 */
  capacity: number;
  /** Embedded terminals address a fixed pane; do not retarget through pane-creation input holds. */
  componentInput?: (paneId: string, data: string) => void;
  componentConnection?: (onState: (connected: boolean) => void, onEvent?: (event: ServerEvent) => void) => AuxiliaryConnection;
  conn: ConnectionPort;
  renderers: RendererPool;
  keys: KeyInputController;
  /** `MouseBridge` は pane ごとに作る（`UiPort`・`rightClick` の設定が pane ごとに違うため）。 */
  createMouseBridge: (term: Terminal, paneId: string) => MouseBridge;
  /**
   * フォーカスの報告（`CSI ? 1004`。xterm.js が focus/blur のたびに `onData` で `\x1b[I`/`\x1b[O` を出す）は、
   * サイズ権限を持つクライアントだけが送る（design「問い合わせの握りつぶし」）。省略時は常に送る。
   */
  hasSizeAuthority?: (paneId: string) => boolean;
  /** `Terminal` の生成オプションの上書き（`host.windowsBuild` からの `windowsPty` 等。T26 が渡す）。 */
  terminalOptions?: Partial<ITerminalOptions>;
  /** 既知の pane サイズ（初回 SNAPSHOT 到着前に 80×24 で一瞬縮まないようにする）。 */
  getInitialSize?: (paneId: string) => { cols: number; rows: number } | undefined;
  /**
   * 作る xterm.js の `scrollback`（行数）。**ここで読んだ値を `TermEntry.scrollback` に持ち、`pane.subscribe` で SNAPSHOT に求める
   * 行数（`ViewSync`）もその値を使う**（20260921-herdr-settings-gaps の D6。D107：以前は指定せず、xterm.js の既定の 1,000 行を
   * 超える分を捨てていた）。省略時は xterm.js の既定。
   */
  getScrollbackLines?: () => number;
  /** 作る xterm.js の配色（いま使っているテーマ。20260921-theme-settings）。省略時は既定（dracula）。開いている端末は `setTheme` で替える。 */
  getTheme?: () => ITheme;
  /**
   * 端末内の画像の addon を作る（20260926-kitty-graphics）。省略時は実物（`@xterm/addon-image`）。`null` を返せば画像無し。
   * 読み込みで投げた場合も画像無しで続ける。
   */
  createImageAddon?: () => ITerminalAddon | null;
  /**
   * 端末への paste イベントにテキストが無く画像があったとき（20260927-clipboard-image-paste。macOS の Cmd+V・ブラウザのメニュー・スマートフォンの長押し）。
   * 省略時は今までどおり xterm.js に任せる（画像だけの貼り付けは空の貼り付けになる）。
   */
  onImagePaste?: (paneId: string, blob: Blob) => void;
  onHidden?: (paneId: string) => void;
  onTerminalData?: (paneId: string, data: string, pointer: boolean, paste: boolean) => boolean;
  onTerminalMouse?: (paneId: string, term: Terminal, bridge: MouseBridge, event: MouseEvent | WheelEvent) => void;
  now?: () => number;
}

/**
 * `TerminalSinkPort` の実装（architecture.md「term/TerminalRegistry.ts」）。pane の id → `TermEntry` の LRU。
 *
 * **architecture の宣言との差**（実装時の判断）: architecture のコンストラクタの型は
 * `(capacity, conn, renderers, keys, mouse: MouseBridge, queries: QueryFilter)` だが、
 * `MouseBridge` は pane ごとの `term`/`paneId`/`rightClick` を持って構築する設計にした（T11）ので、
 * 単一のインスタンスではなく **pane ごとに作るファクトリ**（`createMouseBridge`）を受け取る。
 * `QueryFilter`（T4）は状態を持たない関数（`installQueryFilter`）なので、注入せずそのまま呼ぶ。
 */
export class TerminalRegistry implements TerminalSinkPort {
  private readonly pasteScopes = new Set<string>();
  private readonly entries = new Map<string, TermEntry>();
  private readonly mouseBridges = new Map<string, MouseBridge>();
  private readonly keyDisposables = new Map<string, { dispose(): void }>();
  private readonly visible = new Set<string>();
  /**
   * 端末を使っている者（pane → 持ち主の名前）。**基本画面の `TerminalPane`（"base"）とグラフの上の窓（"window"）の 2 者**が数えられる
   * （20261008-graph-first の X4）。どちらかが持っている間は `visible` に入り、LRU に捨てられない。
   */
  private readonly claims = new Map<string, Set<string>>();
  /**
   * 今の接続でまだ購読していない pane（D107）。作ったとき（`acquire`）と、接続が替わったとき（`markAllUnsubscribed`）に入れ、
   * 表示したとき（`ViewSync.commit` が `takePendingSubscriptions` で取り出す）に `pane.subscribe` を送る。
   */
  private readonly unsubscribed = new Set<string>();
  private readonly now: () => number;
  private inputEnabled = true;
  private readonly mirrors = new Map<string, Set<TerminalMirror>>();
  private mirrorSerial = 0;
  /**
   * pane 以外の端末の受け手（独自コマンドの popup。20260927-custom-command-keys）。popup の端末は prefix を横取りさせないので registry の外で作り、
   * OUTPUT・SNAPSHOT・大きさの変化だけをここから回す。
   */
  private readonly externals = new Map<string, TerminalSinkPort>();

  constructor(private readonly opts: TerminalRegistryOptions) {
    this.now = opts.now ?? (() => Date.now());
  }

  get(paneId: string): TermEntry | undefined {
    return this.entries.get(paneId);
  }

  /** `holder` は持ち主（既定は基本画面の `TerminalPane`。グラフの上の窓は "window"）。同じ持ち主の二重の `acquire` は 1 回と数える。 */
  acquire(paneId: string, holder: string = "base"): TermEntry {
    const claim = this.claims.get(paneId) ?? new Set<string>();
    claim.add(holder);
    this.claims.set(paneId, claim);
    const existing = this.entries.get(paneId);
    if (existing) {
      existing.lastUsed = this.now();
      this.visible.add(paneId);
      return existing;
    }
    const entry = this.create(paneId);
    this.entries.set(paneId, entry);
    this.visible.add(paneId);
    this.unsubscribed.add(paneId);
    this.evictIfNeeded();
    return entry;
  }

  /** 持ち主が手放す。ほかの持ち主が残っている間は `visible` のまま（LRU に捨てられない）。 */
  release(paneId: string, holder: string = "base"): void {
    const wasVisible = this.isVisible(paneId);
    const claim = this.claims.get(paneId);
    claim?.delete(holder);
    if (claim && claim.size > 0) { if (wasVisible && !this.isVisible(paneId)) this.opts.onHidden?.(paneId); return; }
    this.claims.delete(paneId);
    this.visible.delete(paneId);
    if (wasVisible) this.opts.onHidden?.(paneId);
  }

  /**
   * 開いている全端末の配色を替える（20260921-theme-settings の AC2）。**`options.theme` を代入するだけ**——xterm.js は色だけを作り直し
   * （WebGL も追従する）、画面の中身・scrollback・選択・スクロールの位置は触らない（research F21。AC-I5）。端末は作り直さない。
   */
  setTheme(theme: ITheme): void {
    for (const entry of this.entries.values()) entry.term.options.theme = theme;
    for (const sinks of this.mirrors.values()) for (const sink of sinks) sink.setTheme?.(theme);
  }

  /**
   * その pane が**いま画面に出ているか**（20260920-agent-notifications の AC3）。
   * `visible` は `TerminalPane.vue` の `onMounted`／`onBeforeUnmount` と、グラフの上の窓（`terminalHost`）だけが出し入れするので、
   * 「`TerminalPane` か窓が DOM にマウントされている」と同義。zoom 中は 1 つ、モバイルは常に 1 つ、
   * 切り離し・ログイン待ちでは `app-shell` ごと unmount されるので空になる——**どれも正しく出る**。
   *
   * **`visible` は Vue の reactive ではない**ので `watch` できない。知らせる直前に pull で読むこと。
   * 読む側は **`await nextTick()` の後**に呼ぶ（mount/unmount のフックは Vue のパッチ後に走るので、
   * 途中で読むと tab の切り替え中に空を拾う）。
   */
  // 読み取り専用ミラーの保持だけでは、通知を自動で既読にしない。
  isVisible(paneId: string): boolean {
    return this.visible.has(paneId) && [...(this.claims.get(paneId) ?? [])].some(holder => !holder.startsWith("mirror:"));
  }

  evictIfNeeded(): void {
    if (this.entries.size <= this.opts.capacity) return;
    const evictable = [...this.entries.values()]
      .filter((e) => !this.visible.has(e.paneId))
      .sort((a, b) => a.lastUsed - b.lastUsed);
    let overBy = this.entries.size - this.opts.capacity;
    for (const entry of evictable) {
      if (overBy <= 0) break;
      this.dispose(entry.paneId);
      overBy--;
    }
  }

  /**
   * `shown`（今 commit する表示の pane。`ViewSync.commit` が渡す）のうち、今の接続でまだ購読していないものを取り出す
   * （返したものは購読済みとして扱う）。隠れている pane は、次に表示されるまで残す（D107：再接続の後に、LRU に残っている
   * 全ての端末の SNAPSHOT を一度に取り寄せない）。
   */
  takePendingSubscriptions(shown: Iterable<string>): string[] {
    const ids: string[] = [];
    for (const paneId of shown) {
      if (this.unsubscribed.delete(paneId)) ids.push(paneId);
    }
    return ids;
  }

  /**
   * 生きている全ての端末を「今の接続では未購読」にする（新しい接続の `client.hello` が通るたび。`ViewSync.onConnectionOpened`
   * が呼ぶ。D107）。サーバは接続ごとに新しい clientId を振り、前の接続の購読を引き継がない——以前は xterm.js を新しく作った
   * ときしか購読を予約しなかったので、再接続の後は表示中の pane に OUTPUT も SNAPSHOT も届かなかった。
   */
  markAllUnsubscribed(): void {
    for (const paneId of this.entries.keys()) this.unsubscribed.add(paneId);
    for (const paneId of this.mirrors.keys()) this.subscribeMirror(paneId);
  }

  focus(paneId: string): void {
    this.entries.get(paneId)?.term.focus();
  }
  withPaste(paneId:string, action:()=>void):void { this.pasteScopes.add(paneId);try{action();}finally{this.pasteScopes.delete(paneId);} }

  /**
   * xterm.js が出す入力（キー・貼り付け・IME の確定・マウス報告。すべて `onData` を通る）を止める／再開する
   * （D95：接続が `open` でない間は止める）。xterm.js の `disableStdin` は使わない——6.0.0 では内部の
   * textarea を `readOnly` にするため、モバイルでは再接続のたびにソフトキーボードが閉じてしまいうる。
   * `KeyInputController` が `onData` を通さずに直接送るバイト列（`ExtraKeys` の注入・pending の Ctrl/Alt・
   * prefix の二度押しの `\x02`）はここでは止まらない——未接続なら `Connection.sendInput` が捨てる
   * （止めていることは `ReconnectOverlay` が示している）。
   */
  setInputEnabled(enabled: boolean): void {
    this.inputEnabled = enabled;
  }

  /** 現在の配色を、独立した読み取り専用端末にも適用する。 */
  currentTheme(): ITheme { return this.opts.getTheme?.() ?? toXtermTheme(); }

  /** 端末の生成オプションの上書き（`host.windowsBuild` からの `windowsPty` 等）。registry の外で作る端末（独自コマンドの popup）も同じ前提にそろえる。 */
  baseTerminalOptions(): Partial<ITerminalOptions> {
    return { ...this.opts.terminalOptions };
  }

  /**
   * pane 以外の受け手を付ける（独自コマンドの popup）。外す関数を返す（別の受け手に差し替わっていれば何もしない）。
   */
  attachExternal(paneId: string, sink: TerminalSinkPort): () => void {
    this.externals.set(paneId, sink);
    return () => {
      if (this.externals.get(paneId) === sink) this.externals.delete(paneId);
    };
  }

  /** Independent read-only terminals; never move the base DOM or acquire PTY size authority. */
  attachMirror(paneId: string, sink: TerminalMirror, onError: () => void): () => void {
    const holder = `mirror:${++this.mirrorSerial}`;
    const entry = this.acquire(paneId, holder);
    const needsSubscription = this.unsubscribed.has(paneId);
    const sinks = this.mirrors.get(paneId) ?? new Set<TerminalMirror>();
    let live = true, ready = false;
    const pending: (() => void)[] = [];
    const deliver = (fn: () => void) => { if (!live) return; if (ready) fn(); else pending.push(fn); };
    const mirror: TerminalMirror = {
      onOutput: (id, chunk) => deliver(() => sink.onOutput(id, chunk)),
      onSnapshot: (id, cols, rows, text) => deliver(() => sink.onSnapshot(id, cols, rows, text)),
      onSizeChanged: (id, cols, rows) => deliver(() => sink.onSizeChanged(id, cols, rows)),
      setTheme: theme => sink.setTheme?.(theme),
      refreshFonts: () => sink.refreshFonts?.(),
    };
    // Everything already queued before this barrier belongs to the initial state.
    // Events after it are replayed only to the new sink, in arrival order.
    entry.term.write("", () => {
      if (!live) return;
      sink.onSnapshot(paneId, entry.term.cols, entry.term.rows, entry.serialize.serialize({ scrollback: 5000 }));
      ready = true;
      for (const fn of pending) fn();
      pending.length = 0;
    });
    sinks.add(mirror);
    this.mirrors.set(paneId, sinks);
    if (needsSubscription) this.subscribeMirror(paneId, () => { if (live) onError(); });
    return () => {
      live = false;
      pending.length = 0;
      sinks.delete(mirror);
      if (!sinks.size) this.mirrors.delete(paneId);
      this.release(paneId, holder);
    };
  }
  /** Separate connection prevents an app mirror from releasing graph/CLI attachment ownership. */
  createComponentSizeConnection(onState: (connected: boolean) => void, onEvent?: (event: ServerEvent) => void) {
    return this.opts.componentConnection?.(onState, onEvent) ?? this.opts.conn.createAuxiliary?.(onState, onEvent);
  }
  /** Native component input only. The component validates focus, engagement and workspace on every write. */
  sendMirrorInput(paneId: string, data: string): void {
    if (!this.inputEnabled || !this.mirrors.has(paneId) || isFocusReport(data)) return;
    if (this.opts.componentInput) this.opts.componentInput(paneId, data);
    else this.opts.conn.sendInput(paneId, data);
  }

  private subscribeMirror(paneId: string, onError: () => void = () => undefined): void {
    this.unsubscribed.delete(paneId);
    void this.opts.conn.request("pane.subscribe", { paneId, scrollbackLines: this.get(paneId)?.scrollback ?? 1000 }).catch(onError);
  }

  onOutput(paneId: string, chunk: Uint8Array): void {
    for (const sink of this.mirrors.get(paneId) ?? []) sink.onOutput(paneId, chunk);
    const external = this.externals.get(paneId);
    if (external) return external.onOutput(paneId, chunk);
    this.entries.get(paneId)?.term.write(chunk);
  }

  /**
   * 中身を消し、SNAPSHOT の大きさにして書き直す。**消すのは書き込みの列の中で行う**（`\x1bc`＝RIS。xterm.js は
   * `term.reset()` と同じ処理をする。D107）——`term.reset()` はその場で消すが、xterm.js がまだ処理していない書き込み
   * （`term.write` は非同期に処理する）は消さないので、それが消した後の画面に流れ込み、SNAPSHOT の前に古い出力が
   * 重なる。再接続（D107）・流量制御からの再開（design「流量制御」）のように、既に中身のある端末へ SNAPSHOT が届く経路で
   * 起きうる。大きさは先に変えてよい（その前の書き込みは RIS で消える。RIS は大きさを保つ）。
   */
  onSnapshot(paneId: string, cols: number, rows: number, text: string): void {
    for (const sink of this.mirrors.get(paneId) ?? []) sink.onSnapshot(paneId, cols, rows, text);
    const external = this.externals.get(paneId);
    if (external) return external.onSnapshot(paneId, cols, rows, text);
    const entry = this.entries.get(paneId);
    if (!entry) return;
    entry.term.resize(Math.max(1, cols), Math.max(1, rows));
    entry.term.write(`\x1bc${text}`);
  }

  onSizeChanged(paneId: string, cols: number, rows: number): void {
    for (const sink of this.mirrors.get(paneId) ?? []) sink.onSizeChanged(paneId, cols, rows);
    const external = this.externals.get(paneId);
    if (external) return external.onSizeChanged(paneId, cols, rows);
    this.entries.get(paneId)?.term.resize(Math.max(1, cols), Math.max(1, rows));
  }

  /** Discard missing-glyph entries when the bundled icon font finishes loading late. */
  refreshFonts(): void {
    for (const sinks of this.mirrors.values()) for (const sink of sinks) sink.refreshFonts?.();
    for (const { term } of this.entries.values()) {
      term.clearTextureAtlas();
      term.refresh(0, term.rows - 1);
    }
  }

  private create(paneId: string): TermEntry {
    const scrollback = this.opts.getScrollbackLines?.();
    const initialSize = this.opts.getInitialSize?.(paneId);
    const term = new Terminal({
      allowProposedApi: true,
      fontFamily: TERMINAL_FONT_FAMILY,
      theme: this.opts.getTheme?.() ?? toXtermTheme(),
      ...(initialSize ? { cols: Math.max(1, initialSize.cols), rows: Math.max(1, initialSize.rows) } : {}),
      ...(scrollback !== undefined ? { scrollback } : {}),
      ...this.opts.terminalOptions,
    });
    const element = document.createElement("div");
    term.open(element);

    // 画像の addon（Sixel・iTerm2 のインライン画像。サーバが Kitty graphics を iTerm2 形式に作り直して送る）。
    // 無くても端末は動くので、作れない・読み込めない環境（WebGL の上限と同じく GPU 等の制限）では画像無しで続ける。
    try {
      const image = (this.opts.createImageAddon ?? createImageAddon)();
      if (image) term.loadAddon(image);
    } catch {
      // 画像無しで続ける
    }
    const unicode11 = new Unicode11Addon();
    term.loadAddon(unicode11);
    term.unicode.activeVersion = "11";
    const serialize = new SerializeAddon();
    term.loadAddon(serialize);
    const search = new SearchAddon();
    term.loadAddon(search);
    // 問い合わせの握りつぶしは addon を全部読み込んだ後に登録する（xterm.js のハンドラは後から登録したものが先に呼ばれる。
    // 画像の addon は DA1・XTSMGRAPHICS に自分で答えるので、先に登録するとブラウザから応答が出る。20260926-kitty-graphics D8）。
    installQueryFilter(term);

    this.keyDisposables.set(paneId, this.opts.keys.attach(term, paneId));
    const mouseBridge=this.opts.createMouseBridge(term, paneId);
    this.mouseBridges.set(paneId, mouseBridge);
    if(this.opts.onTerminalMouse && term.element) {
      for(const name of ['mousedown','mouseup','mousemove','wheel'] as const)term.element.addEventListener(name,event=>{
        if(!event.defaultPrevented)this.opts.onTerminalMouse?.(paneId,term,mouseBridge,event);
      },{capture:true,passive:false});
    }
    const webgl = this.opts.renderers.tryAcquire(paneId, term);

    // ポインタ操作（マウスの報告・alt screen でのホイールの矢印キーへの変換）から出た入力に印を付ける（D99：
    // `InputGate` は、新しい pane を作る操作の応答待ちの間でも、これは溜めずに元の pane へ送る）。xterm.js は
    // これらを各イベントの処理の中で同期的に `onData` へ出すので、キャプチャ段階で旗を立て、イベントの配送が
    // 終わった後のタスクで下ろす。**マイクロタスクで下ろしてはいけない**——ブラウザ自身が配るイベントでは、
    // リスナーを 1 つ呼び終えるたびにマイクロタスクが走るので、xterm.js のリスナーより前に旗が下りてしまう
    // （実物の Chromium で確認。スクリプトから合成したイベントではこうならないので単体テストでは見えない）。
    let pointerDispatch = false;
    let pointerReset: ReturnType<typeof setTimeout> | undefined;
    const markPointer = (): void => {
      pointerDispatch = true;
      if (pointerReset === undefined) {
        pointerReset = setTimeout(() => {
          pointerDispatch = false;
          pointerReset = undefined;
        }, 0);
      }
    };
    for (const type of POINTER_EVENT_TYPES) element.addEventListener(type, markPointer, { capture: true, passive: true });

    // 画像だけの貼り付け（20260927-clipboard-image-paste）。xterm.js は自分の要素と textarea で paste を受けるので、その祖先で capture して先に見る。
    // テキストがあれば何もしない（今までどおり xterm.js が貼る）。画像を扱うときだけ xterm.js に渡さない（渡すと空の bracketed paste が送られる）。
    const onImagePaste = this.opts.onImagePaste;
    let pasteDispatch=false, pasteReset:ReturnType<typeof setTimeout>|undefined;
    element.addEventListener('paste',()=>{pasteDispatch=true;if(pasteReset!==undefined)clearTimeout(pasteReset);pasteReset=setTimeout(()=>{pasteDispatch=false;pasteReset=undefined;},0);},{capture:true});
    if (onImagePaste) {
      element.addEventListener(
        "paste",
        (ev) => {
          const blob = imageFromDataTransfer((ev as ClipboardEvent).clipboardData);
          if (!blob) return;
          ev.preventDefault();
          ev.stopPropagation();
          onImagePaste(paneId, blob);
        },
        { capture: true },
      );
    }

    term.onData((data) => {
      if (!this.inputEnabled) return; // D95
      if (isFocusReport(data) && this.opts.hasSizeAuthority && !this.opts.hasSizeAuthority(paneId)) return;
      if (this.opts.onTerminalData?.(paneId,data,pointerDispatch,pasteDispatch||this.pasteScopes.has(paneId))) return;
      this.opts.conn.sendInput(paneId, data, pointerDispatch ? "pointer" : undefined);
    });
    term.onBinary(data => {
      if (!this.inputEnabled) return;
      this.opts.conn.sendInput(paneId, Uint8Array.from(data, character => character.charCodeAt(0) & 255), "pointer");
    });

    return {
      paneId,
      term,
      serialize,
      element,
      webgl,
      lastUsed: this.now(),
      copy: new XtermCopyTarget(term, search),
      scrollback,
    };
  }

  /**
   * 全ての端末を捨てる（20260927-multi-host-machines のマシンの切り替え）。pane の id はマシンをまたいで衝突するので、前のマシンの `p1` の中身を
   * 次のマシンの `p1` に見せない。端末の部品（`TerminalPane`）が外れた後に呼ぶ。購読の解除は送らない（その接続はこの後に閉じる）。
   */
  disposeAll(): void {
    for (const paneId of [...this.entries.keys()]) this.dispose(paneId, { notifyServer: false });
    this.mirrors.clear();
  }

  private dispose(paneId: string, opts: { notifyServer?: boolean } = {}): void {
    const entry = this.entries.get(paneId);
    if (!entry) return;
    this.entries.delete(paneId);
    this.opts.onHidden?.(paneId);
    this.visible.delete(paneId);
    this.claims.delete(paneId);
    this.unsubscribed.delete(paneId);
    this.keyDisposables.get(paneId)?.dispose();
    this.keyDisposables.delete(paneId);
    this.mouseBridges.get(paneId)?.dispose();
    this.mouseBridges.delete(paneId);
    this.opts.renderers.release(paneId);
    entry.term.dispose();
    if (opts.notifyServer !== false) void this.opts.conn.request("pane.unsubscribe", { paneId }).catch(() => undefined);
  }
}

/** xterm.js が focus/blur のときに `onData` へ出す DECSET 1004 の報告（`CSI I` / `CSI O`）そのものか。 */
function isFocusReport(data: string): boolean {
  return data === "\x1b[I" || data === "\x1b[O";
}
