import { createApp } from 'vue';
import App from './App.vue';
import AgentTerminalWindow from './components/AgentTerminalWindow.vue';
import { desktopAgentTarget } from './desktop-agent-target';
import '@xterm/xterm/css/xterm.css';
import './style.css';

const fragment = location.hash;
const target = desktopAgentTarget(fragment);
const app = target === undefined ? createApp(App) : createApp(AgentTerminalWindow, { target, fragment });
app.mount('#app');
