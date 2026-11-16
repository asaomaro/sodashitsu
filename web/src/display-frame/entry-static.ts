import { connectBridge } from './bridge';
import { mountStatic } from './static';

const root = document.getElementById('display-root')!;
let renderer: ReturnType<typeof mountStatic> | undefined;
const bridge = connectBridge(window, 'static', {
  render: message => renderer!.render(message),
  data: () => { throw new Error('static data unsupported'); },
  close: () => renderer?.close(),
});
renderer = mountStatic(window, root, value => bridge.action(value));
