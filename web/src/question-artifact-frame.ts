type FrameKind = 'markdown' | 'html';
type FrameAction = 'escape' | 'focus';
type FrameFailure = 'unavailable' | 'navigated';

interface Callbacks {
  action(action: FrameAction): void;
  failure(reason: FrameFailure, wasFocused: boolean): void;
  dark?: boolean;
  pending?(): void;
  rendered?(): void;
  navigation?(action: 'prev' | 'next'): void;
}

const LABEL = '成果物の隔離表示';
const MARKDOWN_SANDBOX = 'allow-scripts allow-popups allow-popups-to-escape-sandbox';

export class QuestionArtifactFrame {
  readonly #frame: HTMLIFrameElement;
  readonly #nonce = crypto.randomUUID();
  readonly #mode: FrameKind;
  readonly #callbacks: Callbacks;
  #source: string | null;
  #port: MessagePort | null = null;
  #loadCount = 0;
  #sent = false;
  #rendered = false;
  #closed = false;
  #deadline: number;
  #documentProbe: string | null = null;
  #probeDeadline: number | undefined;

  constructor(parent: HTMLElement, mode: FrameKind, source: string, callbacks: Callbacks) {
    this.#mode = mode;
    this.#source = source;
    this.#callbacks = callbacks;
    const frame = this.#frame = document.createElement('iframe');
    frame.title = LABEL;
    frame.referrerPolicy = 'no-referrer';
    frame.setAttribute('sandbox', mode === 'markdown' ? MARKDOWN_SANDBOX : 'allow-scripts');
    frame.setAttribute('allow', "camera 'none'; microphone 'none'; clipboard-read 'none'; clipboard-write 'none'; geolocation 'none'");
    frame.addEventListener('load', this.#loaded);
    window.addEventListener('message', this.#hello);
    frame.src = `/ask-view/${mode}.html#${this.#nonce}`;
    this.#deadline = window.setTimeout(() => this.#fail('unavailable'), 8000);
    parent.append(frame);
  }

  #loaded = () => {
    this.#loadCount++;
    if (this.#loadCount === 1) {
      this.#render();
      return;
    }
    // document.write emits one extra load. Accept it only if the original
    // document can still answer over its existing port after that event.
    if (this.#mode === 'html' && this.#sent && this.#loadCount === 2 && this.#port) {
      this.#callbacks.pending?.();
      const probe = this.#documentProbe = crypto.randomUUID();
      this.#probeDeadline = window.setTimeout(() => this.#fail('navigated'), 1500);
      try { this.#port.postMessage({ type: 'document-probe', probe }); }
      catch { this.#fail('navigated'); }
      return;
    }
    this.#fail('navigated');
  };

  #hello = (event: MessageEvent) => {
    if (this.#closed || this.#port || this.#loadCount > 1 || event.source !== this.#frame.contentWindow ||
        event.origin !== 'null' || event.ports.length !== 1) return;
    const data = event.data;
    if (!data || data.type !== 'soda.question.viewer' || data.mode !== this.#mode || data.nonce !== this.#nonce) return;
    window.removeEventListener('message', this.#hello);
    const port = this.#port = event.ports[0]!;
    port.onmessageerror = () => this.#fail('unavailable');
    port.onmessage = this.#message;
    this.#render();
  };

  #render(): void {
    if (this.#closed || this.#loadCount !== 1 || this.#sent || !this.#port || this.#source === null) return;
    const source = this.#source;
    this.#source = null;
    this.#sent = true;
    try {
      this.#port.postMessage({ type: 'render', source, dark: this.#callbacks.dark ?? true });
    } catch {
      this.#fail('unavailable');
    }
  }

  #message = (event: MessageEvent) => {
    if (!this.#sent || this.#closed || !event.data || typeof event.data !== 'object') return;
    const data = event.data;
    if (data.type === 'rendered') {
      this.#rendered = true;
      window.clearTimeout(this.#deadline);
      if (this.#documentProbe === null) this.#callbacks.rendered?.();
    } else if (data.type === 'document-proof' && this.#documentProbe !== null && data.probe === this.#documentProbe) {
      this.#documentProbe = null;
      window.clearTimeout(this.#probeDeadline);
      if (this.#rendered) this.#callbacks.rendered?.();
    } else if (data.type === 'retired') {
      this.#fail('navigated');
    } else if (data.type === 'failed') {
      this.#fail('unavailable');
    } else if (data.type === 'key' && this.#rendered && this.#documentProbe === null &&
        (data.action === 'escape' || data.action === 'focus')) {
      this.#callbacks.action(data.action);
    } else if (data.type === 'key' && this.#rendered && this.#documentProbe === null &&
        (data.action === 'prev' || data.action === 'next')) {
      this.#callbacks.navigation?.(data.action);
    }
  };

  #fail(reason: FrameFailure): void {
    if (this.#closed) return;
    const wasFocused = document.activeElement === this.#frame;
    this.close();
    this.#callbacks.failure(reason, wasFocused);
  }

  close(): void {
    if (this.#closed) return;
    this.#closed = true;
    this.#source = null;
    window.clearTimeout(this.#deadline);
    window.clearTimeout(this.#probeDeadline);
    this.#documentProbe = null;
    window.removeEventListener('message', this.#hello);
    this.#frame.removeEventListener('load', this.#loaded);
    this.#port?.close();
    this.#port = null;
    this.#frame.remove();
  }
}
