import { connectBridge } from './bridge';
import { mountScript } from './script';

const root = document.getElementById('display-root')!;
let renderer: ReturnType<typeof mountScript> | undefined;
const bridge = connectBridge(window, 'script', {
  render: message => renderer!.render(message),
  data: value => renderer!.data(value),
  close: () => renderer?.close(),
});
renderer = mountScript(window, root, bridge);
