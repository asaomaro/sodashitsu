import { connectBridge } from './bridge';
import { mountScript } from './script';

const root = document.getElementById('display-root')!;
let renderer: ReturnType<typeof mountScript> | undefined;
const bridge = connectBridge(window, 'script', {
  render: message => renderer!.render(message),
  theme: value => renderer!.theme(value),
  componentError:(slot,error)=>renderer?.componentError(slot,error),
  viewportState: (maximized,reason) => renderer!.viewportState(maximized,reason),
  data: value => renderer!.data(value),
  close: () => renderer?.close(),
  prefixState: (pending,request_id) => renderer?.prefixState(pending,request_id),
  prefixUpdate: prefix => renderer?.prefixUpdate(prefix),
  agentPickResult: (request_id,selection) => renderer?.agentPickResult(request_id,selection),
  agentModelsResult: (request_id,catalog) => renderer?.agentModelsResult(request_id,catalog),
});
renderer = mountScript(window, root, bridge);
