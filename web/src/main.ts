import { createApp } from 'vue';
import AgentTerminalWindow from './components/AgentTerminalWindow.vue';
import { fileDrag, hasFileUri } from './dropped-file';
import { desktopAgentTarget } from './desktop-agent-target';
import { mountNativeApp } from '../adopted/packages/web/src/native-main';

const fragment = location.hash;
const target = desktopAgentTarget(fragment);
if (target === undefined) {
  void mountNativeApp();
} else {
  window.addEventListener('dragover', event => {
    if (event.defaultPrevented || !fileDrag(event.dataTransfer)) return;
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = 'none';
  });
  window.addEventListener('drop', event => {
    if (!event.defaultPrevented && (fileDrag(event.dataTransfer) || hasFileUri(event.dataTransfer))) event.preventDefault();
  });
  createApp(AgentTerminalWindow, { target, fragment }).mount('#app');
}
