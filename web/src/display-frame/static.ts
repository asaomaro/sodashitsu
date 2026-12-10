import { themeRenderer } from './theme';
import { Marked } from 'marked';
import { CONTENT_BYTES, action, type Action, type ParentMessage } from './protocol';
import { sanitize } from './sanitize';
import { text, ProtocolError } from '../protocol';

const markdown = new Marked({ async: false, gfm: true });
export function mountStatic(window: Window & typeof globalThis, root: HTMLElement, send: (value: Omit<Action, 'type'>) => void) {
  let rendered = false, closed = false;
  const theme = themeRenderer(window);
  let lastFocus: HTMLElement | null = null;
  const focusElement = window.HTMLElement.prototype.focus, matches = window.Element.prototype.matches;
  const remember = (event: FocusEvent) => { if (!closed && event.target instanceof window.HTMLElement && root.contains(event.target)) lastFocus = event.target; };
  const restore = () => {
    if (!closed && window.document.hasFocus() && lastFocus?.isConnected && root.contains(lastFocus) && !matches.call(lastFocus, ':disabled') && window.document.activeElement === window.document.body) focusElement.call(lastFocus, { preventScroll: true });
  };
  const getAttribute = window.Element.prototype.getAttribute;
  const emit = (name: string, data?: Record<string, string>) => {
    const value = action({ type: 'action', action: name, ...(data === undefined ? {} : { data }) });
    send({ action: value.action, ...(value.data === undefined ? {} : { data: value.data }) });
  };
  const click = (event: MouseEvent) => {
    const target = event.target instanceof window.Element ? event.target : null;
    const link = target?.closest('a');
    if (link && root.contains(link)) event.preventDefault();
    const button = target?.closest('button');
    if (!button || !root.contains(button) || !(button instanceof window.HTMLButtonElement) || button.disabled) return;
    const name = button.getAttribute('data-soda-action');
    if (!name) return;
    event.preventDefault();
    if (!event.isTrusted || closed) return;
    try { const value = button.getAttribute('value'); emit(name, value === null ? undefined : { value }); } catch { /* Invalid author input has no effect. */ }
  };
  const submit = (event: SubmitEvent) => {
    event.preventDefault(); // All forms, including forms without an explicit action.
    if (!event.isTrusted || closed || !(event.target instanceof window.HTMLFormElement) || !root.contains(event.target)) return;
    const name = getAttribute.call(event.target, 'data-soda-action');
    if (!name) return;
    try {
      const data: Record<string, string> = Object.create(null) as Record<string, string>;
      const formData = new window.FormData(event.target, event.submitter instanceof window.HTMLButtonElement || event.submitter instanceof window.HTMLInputElement ? event.submitter : undefined);
      for (const [key, value] of formData) {
        if (typeof value !== 'string' || Object.hasOwn(data, key)) throw new ProtocolError();
        data[key] = value;
      }
      emit(name, data);
    } catch { /* Duplicate names/files/over-budget fields never become a lossy action. */ }
  };
  root.addEventListener('click', click);
  root.addEventListener('submit', submit);
  root.addEventListener('focusin', remember); window.addEventListener('focus', restore);
  return {
    render(message: Extract<ParentMessage, { type: 'render' }>) {
      if (closed || rendered || message.format === 'script-html') throw new ProtocolError();
      const content = text(message.content, CONTENT_BYTES);
      theme.apply(message.appearance);
      rendered = true;
      if (message.format === 'text') { const pre = window.document.createElement('pre'); pre.className = 'soda-text'; pre.textContent = content; root.replaceChildren(pre); }
      else root.replaceChildren(sanitize(window, message.format === 'markdown' ? markdown.parse(content, { async: false }) : content));
    },
    theme(value:import('./protocol').Appearance) { if(closed||!rendered)throw new ProtocolError();theme.apply(value); },
    close() {
      if (closed) return;
      closed = true; lastFocus = null; root.removeEventListener('focusin', remember); window.removeEventListener('focus', restore); root.removeEventListener('click', click); root.removeEventListener('submit', submit); root.replaceChildren();
    },
  };
}
