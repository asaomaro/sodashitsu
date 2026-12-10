<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue';
import { Client, type Phase } from '../client';
import type { ClipboardImageInput } from '../clipboard-image';
import { droppedFileMessage, type DroppedFileInput } from '../dropped-file';
import { desktopAgentPane, type DesktopAgentTarget } from '../desktop-agent-target';
import { paneCaption, type Pane, type PaneStatus } from '../protocol';
import { ResizeScheduler, type ResizeObservation } from '../resize';
import LoginView from './LoginView.vue';
import TerminalPane from './TerminalPane.vue';

const props = defineProps<{ target: DesktopAgentTarget | null; fragment: string }>();
const { target, fragment } = props;
const phase = ref<Phase>('connecting');
const pane = shallowRef<Pane>();
const status = shallowRef<PaneStatus | null>(null);
const terminal = ref<InstanceType<typeof TerminalPane> | null>(null);
const invalid = ref(target ? '' : '起動時に指定された端末を確認できません。');
const error = ref('');
const loginBusy = ref(false);
let stopped = false;
let selected = false;
const expiredRun = '指定された端末の実行は終了したか、別の実行に切り替わりました。';

const connectionLabel: Record<Phase, string> = {
  connecting: '接続中', ready: '接続済み', reconnecting: '再接続中',
  offline: '未接続', auth_required: 'ログインが必要です', protocol_error: '更新エラー',
};
const messages: Record<string, string> = {
  unauthorized: '認証に失敗しました。トークンを確認してください。',
  input_discarded: '未送信の入力を破棄しました。',
  clipboard_image_limit: '画像は16 MiBまで貼り付けられます。',
  clipboard_image_invalid: '画像の形式を確認してください。',
  clipboard_image_failed: '画像の保存を確認できませんでした。',
};
const active = computed(() => !!target && !invalid.value && phase.value === 'ready' && !!pane.value &&
  status.value?.status === 'running' && status.value.run_id === target.run_id);
const current = () => !stopped && active.value && location.hash === fragment;

function invalidate(message: string): void {
  if (invalid.value) return;
  invalid.value = message;
  void client.view([], null).catch(error => client.report(error));
}

const client = new Client({
  inlineImages: true,
  phase(value) {
    phase.value = value;
    if (value !== 'ready') status.value = null;
  },
  state(value) {
    if (!target) return;
    pane.value = desktopAgentPane(value, target);
    if (!pane.value) {
      invalidate('指定された端末はこのワークスペースにありません。');
    } else if (!selected && !invalid.value && !stopped) {
      selected = true;
      void client.view([target.pane_id], target.pane_id).catch(error => client.report(error));
    }
  },
  status(id, value) {
    if (!target || id !== target.pane_id) return;
    status.value = value;
    if (value && (value.status !== 'running' || value.run_id !== target.run_id)) {
      invalidate(expiredRun);
    }
  },
  async render(snapshot, renderCurrent) {
    if (!target || snapshot.header.pane_id !== target.pane_id || snapshot.header.run_id !== target.run_id || !current()) return false;
    await nextTick();
    const view = terminal.value;
    if (!view || !current()) return false;
    const owns = () => current() && renderCurrent() && terminal.value === view;
    return await view.apply(snapshot, owns) && owns();
  },
  notice: show,
}, undefined, target ?? undefined);

const sizes = new ResizeScheduler((pane, run, ...size) => client.resize(pane, run, ...size),
  error => { if (current()) client.report(error); });
watch(()=>[active.value,client.appGeneration] as const, ([value,epoch]) => sizes.view(value && target ? new Map([[target.pane_id, target.run_id]]) : new Map(),epoch), { flush: 'sync', immediate: true });

async function login(token: string): Promise<void> {
  loginBusy.value = true;
  error.value = '';
  try { await client.login(token); }
  catch (error) { if (!stopped) client.report(error); }
  finally {
    if (stopped) client.dispose();
    loginBusy.value = false;
  }
}

function input(bytes: Uint8Array, guard?: () => boolean): void {
  if (!target || !current()) return;
  try { client.input(target.pane_id, bytes, guard ? () => current() && guard() : current); }
  catch (error) { client.report(error); }
}

function paste(request: ClipboardImageInput): void {
  if (!target || !current()) return;
  try { client.inputClipboardImage(target.pane_id, { ...request, modes: () => current() ? request.modes() : null }); }
  catch (error) { client.report(error); }
}

function fileOwner(run: string): (() => boolean) | null {
  if (!target || !current() || target.run_id !== run) return null;
  const owner = client.droppedFileOwner(target.pane_id, run);
  return owner ? () => current() && owner() : null;
}

function drop(request: DroppedFileInput): void {
  if (!target || !current()) return;
  terminal.value?.focus();
  try { client.inputDroppedFile(target.pane_id, { ...request, modes: () => current() ? request.modes() : null }); }
  catch (error) { client.report(error); }
}

function show(code: string): void {
  if (code === 'not_found') invalidate('指定された端末は利用できません。');
  else if (code === 'run_changed') invalidate(expiredRun);
  else error.value = messages[code] ?? droppedFileMessage(code) ?? `操作を完了できませんでした（${code}）。`;
}

function resize(observation: ResizeObservation): void {
  if (target && current()) sizes.resize(target.pane_id, target.run_id, observation);
}

function changedFragment(): void {
  if (location.hash !== fragment) invalidate('この窓の端末指定が変わりました。新しい窓を開いてください。');
}

function stop(): void {
  if (stopped) return;
  stopped = true;
  sizes.dispose();
  client.dispose();
}

onMounted(() => {
  if (!target) return;
  window.addEventListener('hashchange', changedFragment);
  window.addEventListener('pagehide', stop);
  void client.start().catch(error => client.report(error));
});
onBeforeUnmount(() => {
  window.removeEventListener('hashchange', changedFragment);
  window.removeEventListener('pagehide', stop);
  stop();
});
</script>

<template>
  <LoginView v-if="!invalid && phase === 'auth_required'" :busy="loginBusy" :error="error" @login="login" />
  <main v-else class="app-shell">
    <header class="terminal-toolbar">
      <div class="terminal-heading">
        <strong>{{ pane ? paneCaption(pane) : 'エージェント端末' }}</strong>
        <small v-if="target">ペイン {{ target.pane_id.slice(0, 8) }} · 実行 {{ target.run_id.slice(0, 8) }}</small>
      </div>
      <span v-if="!invalid" class="connection" :data-phase="phase" role="status">{{ connectionLabel[phase] }}</span>
    </header>
    <p v-if="invalid || error" class="notice" role="alert">{{ invalid || error }}</p>
    <TerminalPane v-if="active" ref="terminal" enabled resizable :blocked="false" clipboard-images dropped-files :file-owner="fileOwner" :terminal-files="run=>target ? client.terminalFiles(target.pane_id,run) : null"
      @input="input" @clipboard-image="paste" @dropped-file="drop" @resize="resize" @notice="show" />
  </main>
</template>

<style scoped>
.app-shell{height:100dvh;display:flex;flex-direction:column;overflow:hidden;background:var(--soda-bg,#191b25);color:var(--soda-fg,#f1f2f5);font-family:var(--soda-font-ui,Inter,'Noto Sans JP',system-ui,sans-serif)}
.terminal-toolbar{display:flex;align-items:center;flex-wrap:wrap;gap:8px;padding:13px 18px;background:var(--soda-surface,#242632);border-bottom:1px solid var(--soda-border,#343846)}
.terminal-heading{flex:1;min-width:120px;overflow:hidden}
.terminal-heading strong,.terminal-heading small{display:block;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.terminal-heading small{margin-top:4px;color:var(--soda-muted,#a4a9be);font-size:11px}
.connection{font-size:12px;color:var(--soda-muted,#a4a9be);white-space:nowrap}
.connection::before{content:'';display:inline-block;width:7px;height:7px;border-radius:50%;margin-right:7px;background:#e8bd77}
.connection[data-phase=ready]::before{background:#74d9ad}
.notice{margin:0;padding:9px 20px;background:#463440;color:#ffe0e7;font-size:13px}
:deep(.terminal-host){flex:1;min-height:0;min-width:0;overflow:hidden;padding:8px 0 0 8px}
:deep(.terminal-host .xterm){height:100%}
</style>
