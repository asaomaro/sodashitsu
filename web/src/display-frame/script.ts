import { action, CONTENT_BYTES, type ParentMessage } from './protocol';
import { text, ProtocolError } from '../protocol';
import type { connectBridge } from './bridge';

type Bridge = Pick<ReturnType<typeof connectBridge>, 'action' | 'escape' | 'fail'>;
/** Same realm as the author, deliberately not an authorization boundary or an OS sandbox. */
export function mountScript(window: Window & typeof globalThis, root: HTMLElement, bridge: Bridge) {
  const add = window.addEventListener.bind(window), remove = window.removeEventListener.bind(window);
  const dispatch = window.dispatchEvent.bind(window), Message = window.MessageEvent;
  const replaceChildren = window.Element.prototype.replaceChildren;
  const replaceChild = window.Node.prototype.replaceChild;
  const createElement = window.document.createElement.bind(window.document);
  let rendered = false, closed = false;
  const escape = (event: KeyboardEvent) => {
    if (closed || !event.isTrusted || event.key !== 'Escape') return;
    event.preventDefault(); event.stopImmediatePropagation(); bridge.escape();
  };
  const error = () => { if (!closed) bridge.fail(); };
  // Register before any author markup/script. No function/host object is put on an event.
  add('keydown', escape, true); add('error', error); add('unhandledrejection', error);
  const api = Object.freeze({
    action(name: unknown, data?: unknown): boolean {
      if (closed || !rendered) return false;
      try {
        const value = action({ type: 'action', action: name, ...(data === undefined ? {} : { data }) });
        bridge.action({ action: value.action, ...(value.data === undefined ? {} : { data: value.data }) });
        return true;
      } catch { return false; }
    },
  });
  Object.defineProperty(window, 'soda', { value: api, configurable: false, writable: false, enumerable: true });
  return {
    render(message: Extract<ParentMessage, { type: 'render' }>) {
      if (closed || rendered || message.format !== 'script-html') throw new ProtocolError();
      const content = text(message.content, CONTENT_BYTES);
      const template = createElement('template');
      template.innerHTML = content;
      const scripts = Array.from(template.content.querySelectorAll('script'));
      rendered = true;
      replaceChildren.call(root, template.content);
      // Scripts created by parsing a template are inert. Activate only inline scripts,
      // in document order, after the already-installed fixed bridge/API and key capture.
      for (const original of scripts) {
        if (closed) break;
        const parent = original.parentNode;
        if (!parent) continue;
        const script = createElement('script');
        const type = original.getAttribute('type');
        if (type !== null) script.setAttribute('type', type);
        // No external script loader. CSP also denies self/eval/blob script sources.
        if (!original.hasAttribute('src')) script.textContent = original.textContent;
        replaceChild.call(parent, script, original);
      }
    },
    data(value: unknown) {
      if (closed || !rendered) throw new ProtocolError();
      dispatch(new Message('message', { data: value }));
    },
    close() {
      if (closed) return;
      closed = true;
      remove('keydown', escape, true); remove('error', error); remove('unhandledrejection', error);
      replaceChildren.call(root);
    },
  };
}
