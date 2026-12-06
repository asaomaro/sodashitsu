import { connectBridge } from './bridge';
import { mountStatic } from './static';

const root = document.getElementById('display-root')!;
let renderer: ReturnType<typeof mountStatic> | undefined;
let closed = false;
const escape = (event: KeyboardEvent) => {
  if (closed || !event.isTrusted || event.isComposing || event.key !== 'Escape') return;
  event.preventDefault(); event.stopImmediatePropagation(); bridge.escape();
};
const bridge = connectBridge(window, 'static', {
  render: message => renderer!.render(message),
  theme: value => renderer!.theme(value),
  data: () => { throw new Error('static data unsupported'); },
  close: () => {
    closed = true; window.removeEventListener('keydown', escape, true); renderer?.close();
  },
});
window.addEventListener('keydown', escape, true);
renderer = mountStatic(window, root, value => bridge.action(value));
