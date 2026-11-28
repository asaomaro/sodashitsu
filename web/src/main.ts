import { createApp } from 'vue';
import App from './App.vue';
import AgentTerminalWindow from './components/AgentTerminalWindow.vue';
import { fileDrag, hasFileUri } from './dropped-file';
import { desktopAgentTarget } from './desktop-agent-target';
import '@xterm/xterm/css/xterm.css';
import './style.css';

window.addEventListener('dragover', event => {
  if (event.defaultPrevented || !fileDrag(event.dataTransfer)) return;
  event.preventDefault();
  if (event.dataTransfer) event.dataTransfer.dropEffect = 'none';
});
window.addEventListener('drop', event => {
  if (!event.defaultPrevented && (fileDrag(event.dataTransfer) || hasFileUri(event.dataTransfer))) event.preventDefault();
});

const fragment = location.hash;
const target = desktopAgentTarget(fragment);
const app = target === undefined ? createApp(App) : createApp(AgentTerminalWindow, { target, fragment });
app.mount('#app');
