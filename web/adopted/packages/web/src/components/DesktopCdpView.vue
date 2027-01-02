<script setup lang="ts">
import "./viewportMaximize.css";
import { useViewportMaximize } from "./useViewportMaximize.js";
import { LOCAL_MACHINE_ID } from "@sodashitsu/client-core";
import { computed, inject, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {DesktopViewerMessage, type DesktopInput} from "@sodashitsu/protocol";
import {NativeCdpKey} from "../injection.js";
import {CdpServerMessage,CdpFrameUrls} from "../../../../../candidate/native-cdp-protocol";
import type {CdpLease} from "../../../../../candidate/native-cdp-port";

const props = defineProps<{ enabled: boolean; machineId?:string; machineLabel?:string }>();
const remote = computed(() => !!props.machineId && props.machineId !== LOCAL_MACHINE_ID);
const cdp=inject(NativeCdpKey,undefined);
let lease:CdpLease|undefined;
const blobUrls=new CdpFrameUrls();
function revokeFrames(){blobUrls.clear();}
function retire(){++frameEpoch;decoding=false;lastSeq=0;revokeFrames();lease?.release();lease=undefined;}
const transportError = ref("");
const canvas = ref<HTMLCanvasElement>();
const surface = ref<HTMLElement>();
const screen = ref<HTMLDivElement>();
const sourceSize = ref({ width: 0, height: 0 });
const maximized = useViewportMaximize(surface);
const infoOpen = ref(false);
const toolbarCollapsed = ref(false), inputCollapsed = ref(false);
const textInput = ref<HTMLInputElement>();
async function toggleToolbar(): Promise<void> {
  toolbarCollapsed.value = !toolbarCollapsed.value;
  if (toolbarCollapsed.value) infoOpen.value = false;
  await nextTick();
  (control.value ? canvas.value : surface.value)?.focus({preventScroll:true});
}
async function toggleTextInput(): Promise<void> {
  inputCollapsed.value = !inputCollapsed.value;
  await nextTick();
  (inputCollapsed.value ? canvas.value : textInput.value)?.focus({preventScroll:true});
}
let maximizeEscapeDown = false;
function leaveMaximized(): void {
  if (!maximized.value) return;
  maximized.value = false;
  release();
  scheduleFit();
}
async function toggleMaximize(): Promise<void> {
  if (!props.enabled) return;
  if (maximized.value) leaveMaximized();
  else { maximized.value = true; infoOpen.value = false; }
  await nextTick();
  (control.value ? canvas.value : surface.value)?.focus({preventScroll:true});
  scheduleFit();
}
function maximizeKey(event: KeyboardEvent): void {
  if (event.key !== "Escape") return;
  const local = maximized.value || (maximizeEscapeDown && (event.type === "keyup" || event.repeat));
  if (event.type === "keydown") {
    if (!event.repeat || maximized.value) maximizeEscapeDown = maximized.value;
  } else maximizeEscapeDown = false;
  if (!local) return;
  event.preventDefault();
  event.stopPropagation();
  if (event.type === "keydown") {
    leaveMaximized();
    void nextTick(() => { (control.value ? canvas.value : surface.value)?.focus({preventScroll:true}); scheduleFit(); });
  }
}
const socket = ref<WebSocket>();
const connected = ref(false),
  allowInput = ref(false),
  control = ref(false);
const title = ref(""),
  note = ref("接続を準備しています"),
  invitationToken = ref("");
const remember = ref(true);
const launcherAvailable = ref(false), launcherBusy = ref(false), launchPending = ref(false);
const launchTargets = ref<{id:string;title:string}[]>([]), launchTarget = ref("");
const stoppedExplicitly = ref(false);
let reconnectTimer: ReturnType<typeof setTimeout> | undefined;
function launchWindows(): void {
  focusSurface(); relinquish(); launchPending.value = true;
  send({type:"launch"});
}
function refreshLaunchTargets(): void {
  focusSurface();
  send({type:"launchTargets"});
}
function connectLaunched(): void {
  if (!launchTarget.value) return;
  focusSurface(); launchPending.value = true;
  send({type:"launchConnect",targetId:launchTarget.value});
}
function disconnectAndStop(): void {
  focusSurface();
  relinquish();
  stoppedExplicitly.value = true;
  send({ type: "stop" });
  invitationToken.value = "";
  launchTargets.value = [];
  launchPending.value = false;
}
const invitation = computed(() => !remote.value && invitationToken.value ?
  `sodactl cdp-bridge --soda ${JSON.stringify(location.origin)} --token ${invitationToken.value}${remember.value ? " --remember" : ""} --allow-input --allow-fit` : "");
type Device = { id: string; title: string; online: boolean; busy: boolean };
const devices = ref<Device[]>([]), selectedDevice = ref("");
const forgetting=ref("");let forgetWasActive=false,forgetNotice="";
const selected = computed(() => devices.value.find(d => d.id === selectedDevice.value));
const text = ref("");
type PointerInput = Extract<DesktopInput, { kind: "pointer" }>;
let wheel: PointerInput | undefined;
let wheelTimer: ReturnType<typeof setTimeout> | undefined;
function cancelWheel(): void {
  clearTimeout(wheelTimer);
  wheelTimer = undefined;
  wheel = undefined;
}
function flushWheel(): void {
  const pending = wheel;
  cancelWheel();
  if (pending && props.enabled && control.value && connected.value)
    send({ type: "input", input: pending });
}
const allowFit = ref(false), fit = ref(false);
let viewportSize = { width: 0, height: 0 };
let resizeObserver: ResizeObserver | undefined;
let fitTimer: ReturnType<typeof setTimeout> | undefined;
let lastFit = "";
function scheduleFit(): void {
  clearTimeout(fitTimer);
  if (!fit.value || !allowFit.value || !control.value || !props.enabled) return;
  fitTimer = setTimeout(() => {
    if (!fit.value || !allowFit.value || !control.value || !props.enabled || !screen.value) return;
    // ResizeObserver retains fractional CSS pixels. clientWidth/clientHeight
    // round them and can request a source just larger than the actual surface.
    const w = viewportSize.width, h = viewportSize.height;
    if (document.hidden || w < 160 || h < 120) {
      cancelWheel();
      if (lastFit) send({ type: "viewport", size: null });
      lastFit = "";
      return;
    }
    const scale = Math.min(1, 4096 / w, 2400 / h);
    const size = { width: Math.floor(w * scale), height: Math.floor(h * scale) };
    if (size.width < 160 || size.height < 120) {
      cancelWheel();
      if (lastFit) send({ type: "viewport", size: null });
      lastFit = "";
      return;
    }
    const key = `${size.width}x${size.height}`;
    if (key !== lastFit) {
      lastFit = key;
      cancelWheel();
      send({ type: "viewport", size });
    }
  }, 200);
}
let width = 0,
  height = 0,
  generation = 0,
  frameEpoch = 0;
let decoding=false,lastSeq=0;
let pointerAt = 0;
let lastClick = { at: -Infinity, x: 0, y: 0, button: -1, count: 0 };
const pressed = new Map<string, { key: string; code: string }>();
function send(value: unknown): void {
  const parsed=DesktopViewerMessage.safeParse(value);
  if(!parsed.success||!lease?.current()||socket.value?.readyState!==WebSocket.OPEN)return;
  const message=parsed.data;
  if(socket.value.bufferedAmount>=16384){note.value="接続の送信待ちが大きすぎます。再接続してください";retire();return;}
  if(remote.value&&(message.type==='launch'||message.type==='launchConnect'||message.type==='launchTargets'||message.type==='invite'))return;
  if(message.type==='forget' && forgetting.value)return;
  try{socket.value.send(JSON.stringify(message));}catch{retire();return;}
  if(message.type==='forget'){forgetting.value=message.deviceId;forgetWasActive=connected.value && selectedDevice.value===message.deviceId;forgetNotice="";}
  // One physical viewer owns at most one share. Stop ends this lease; a new
  // read-only viewer requires an explicit click on the original reconnect button.
  if(message.type==='stop')retire();
}
function release(): void {
  cancelWheel();
  for (const v of pressed.values())
    send({
      type: "input",
      input: { kind: "key", event: "keyUp", ...v, modifiers: 0, repeat: false },
    });
  pressed.clear();
}
function relinquish(): void {
  clearTimeout(fitTimer);
  fit.value = false;
  lastFit = "";
  release();
  send({ type: "control", enabled: false });
  control.value = false;
}
function focusSurface(): void { surface.value?.focus({ preventScroll: true }); }
function attachRegistered(): void {
  // The clicked connect button becomes disabled when sharing starts. Keep
  // focus inside the native surface so the direct app remains operable.
  focusSurface();
  send({ type: "connect", deviceId: selectedDevice.value });
}
function connect(): void {
  clearTimeout(reconnectTimer);
  reconnectTimer = undefined;
  stoppedExplicitly.value = false;
  const epoch = ++generation;
  forgetNotice="";
  transportError.value = "";
  retire();
  let selected:CdpLease;
  try {if(!cdp)throw Error("cdp unavailable");selected=cdp.open(props.machineId ?? LOCAL_MACHINE_ID);}
  catch {note.value="接続先のVSCode共有を利用できません。";return;}
  lease=selected;
  const ws=selected.socket;
  socket.value=ws;
  ws.onopen = () => { if(epoch===generation && selected.current())note.value="共有元を選択するか接続してください"; };
  ws.onmessage = async (ev) => {
    if (epoch !== generation || !selected.current()) return;
    let m:ReturnType<typeof CdpServerMessage.parse>;
    try {
      if(typeof ev.data!=="string" || ev.data.length>4*1024*1024)throw Error("invalid CDP message");
      m=CdpServerMessage.parse(JSON.parse(ev.data));
      if(remote.value && m.type==='invitation')throw Error("remote invitation unavailable");
      if(m.type==='status' && (m.control&&(!m.connected||!m.allowInput)||m.allowFit&&!m.allowInput))throw Error("invalid CDP capability");
    } catch {
      note.value="共有元からの応答を確認できません。";retire();return;
    }
    if (m.type === "status") {
      devices.value = Array.isArray(m.devices) ? m.devices.filter((d: Device) =>
        d && typeof d.id === "string" && typeof d.title === "string" &&
        typeof d.online === "boolean" && typeof d.busy === "boolean") : [];
      const confirmed=!!forgetting.value && !devices.value.some(d=>d.id===forgetting.value);
      if(confirmed){forgetting.value="";forgetNotice="共有元は一覧にありません。";}
      if (!devices.value.some(d => d.id === selectedDevice.value))
        selectedDevice.value = devices.value.find(d => d.online && !d.busy)?.id ?? devices.value[0]?.id ?? "";
      launcherAvailable.value = m.launcherAvailable;
      launcherBusy.value = m.launcherBusy;
      launchPending.value = m.launchPending;
      connected.value = m.connected === true;
      if (connected.value) launchTargets.value = [];
      allowInput.value = m.allowInput === true;
      allowFit.value = m.allowFit === true;
      control.value = m.control === true;
      title.value = String(m.title ?? "");
      note.value = launchPending.value ? "VSCodeの起動・接続を準備しています" : connected.value
        ? control.value
          ? "操作中"
          : "閲覧中"
        : launchTargets.value.length > 0
          ? `起動済みのVSCodeが ${launchTargets.value.length} 件あります。選択して接続できます`
          : "共有元が接続されていません";
      if (!connected.value) {
        ++frameEpoch;decoding=false;lastSeq=0;revokeFrames();
        width = height = 0;
        canvas.value?.getContext("2d")?.clearRect(0, 0, canvas.value.width, canvas.value.height);
      } else invitationToken.value = "";
      if(confirmed){note.value=forgetNotice;if(forgetWasActive)retire();forgetWasActive=false;}
    } else if (m.type === "launchTargets") {
      launchTargets.value = m.targets;
      if (!launchTargets.value.some(t => t.id === launchTarget.value)) {
        launchTarget.value = launchTargets.value[0]?.id ?? "";
      }
      if (!connected.value && !launchPending.value) {
        note.value = launchTargets.value.length > 0
          ? `起動済みのVSCodeが ${launchTargets.value.length} 件あります。選択して接続できます`
          : "起動済みのVSCodeは見つかりませんでした。「VSCodeを起動・接続」から開始できます";
      }
    } else if (m.type === "invitation") {
      invitationToken.value = m.token;
      note.value =
        "初回はこのコマンドをWindows側で実行してください（5分・一回限り）。登録後は一覧から接続でき、ブリッジは共有停止後も待機します。";
    } else if (m.type === "error") {
      launchPending.value = false;
      if(forgetting.value){note.value="登録解除の結果を確認できません。再接続して一覧を確認してください。";retire();return;}
      note.value = String(m.message ?? "接続できませんでした");
    } else if (m.type === "frame" && typeof m.data === "string") {
      const frameStamp=frameEpoch;
      if(decoding || m.seq<=lastSeq){note.value="画像の順序が不正です";send({type:"stop"});return;}
      decoding=true;
      let url:string|undefined;
      try {
        url=blobUrls.create(m.data);
        const image=new Image();image.src=url;await image.decode();
        if(epoch!==generation||frameStamp!==frameEpoch||!selected.current()||!connected.value||!canvas.value)return;
        if(image.naturalWidth<1||image.naturalHeight<1||image.naturalWidth>4096||image.naturalHeight>4096||image.naturalWidth*image.naturalHeight>8000000)throw Error('image too large');
        canvas.value.width=image.naturalWidth;canvas.value.height=image.naturalHeight;
        const context=canvas.value.getContext("2d");if(!context)throw Error("描画先がありません");context.drawImage(image,0,0);
        if(width!==m.width||height!==m.height)cancelWheel();
        width=m.width;height=m.height;sourceSize.value={width,height};canvas.value.dataset.frame=String(m.seq);
        lastSeq=m.seq;send({type:"ack",seq:m.seq});
      } catch {
        if(epoch===generation&&frameStamp===frameEpoch&&selected.current()) {note.value="画像を読み込めませんでした";send({type:"stop"});}
      } finally {if(frameStamp===frameEpoch)decoding=false;if(url)blobUrls.revoke(url);}

    }
  };
  ws.onclose = () => {
    if (epoch !== generation) return;
    const wasConnected = connected.value;
    retire();
    connected.value = control.value = false;
    launchPending.value = launcherBusy.value = false;
    invitationToken.value = "";
    pressed.clear();
    ++frameEpoch;
    width = height = 0;
    canvas.value?.getContext("2d")?.clearRect(0, 0, canvas.value.width, canvas.value.height);
    if (stoppedExplicitly.value) {
      note.value = launcherAvailable.value
        ? "共有を停止し、VSCodeを終了しました"
        : "共有を停止しました";
      reconnectTimer = setTimeout(() => {
        if (epoch === generation) connect();
      }, 1500);
    } else if (wasConnected && launcherAvailable.value) {
      note.value = "VSCode側が終了したため共有を終了しました";
      reconnectTimer = setTimeout(() => {
        if (epoch === generation) connect();
      }, 1500);
    } else {
      note.value = forgetting.value ? "登録解除の結果を確認できません。再接続して一覧を確認してください。" : forgetNotice || transportError.value || "接続が終了しました。再接続してください";
    }
    forgetting.value="";forgetWasActive=false;
  };
  ws.onerror = () => {
    note.value = "接続できませんでした";
  };
}
function input(value: DesktopInput): void {
  if (!props.enabled || !control.value || !connected.value) return;
  if (value.kind === "pointer" && value.event === "mouseWheel") {
    if (wheel && (wheel.x !== value.x || wheel.y !== value.y ||
      wheel.modifiers !== value.modifiers || wheel.buttons !== value.buttons ||
      (wheel.deltaX !== 0 && value.deltaX !== 0 && Math.sign(wheel.deltaX) !== Math.sign(value.deltaX)) ||
      (wheel.deltaY !== 0 && value.deltaY !== 0 && Math.sign(wheel.deltaY) !== Math.sign(value.deltaY)))) flushWheel();
    wheel = { ...value,
      deltaX: Math.max(-10000, Math.min(10000, (wheel?.deltaX ?? 0) + value.deltaX)),
      deltaY: Math.max(-10000, Math.min(10000, (wheel?.deltaY ?? 0) + value.deltaY)),
    };
    wheelTimer ??= setTimeout(flushWheel, 32);
  } else {
    flushWheel();
    send({ type: "input", input: value });
  }
}
function modifiers(e: MouseEvent | KeyboardEvent): number {
  return (
    Number(e.altKey) | (Number(e.ctrlKey) * 2) | (Number(e.metaKey) * 4) | (Number(e.shiftKey) * 8)
  );
}
function pointer(e: PointerEvent | WheelEvent): void {
  if (!control.value || !props.enabled || !width || !height || !canvas.value) return;
  if (e.type === "pointercancel") {
    relinquish();
    return;
  }
  if (e.type === "pointermove" && performance.now() - pointerAt < 30) return;
  pointerAt = performance.now();
  const r = canvas.value.getBoundingClientRect();
  if (!r.width || !r.height) return;
  let x = ((e.clientX - r.left) * width) / r.width,
    y = ((e.clientY - r.top) * height) / r.height;
  if (e.type === "pointerup") {
    x = Math.max(0, Math.min(width - 0.001, x));
    y = Math.max(0, Math.min(height - 0.001, y));
  }
  if (x < 0 || y < 0 || x >= width || y >= height) return;
  e.preventDefault();
  if (e.type === "pointerdown") {
    const now = performance.now();
    const repeated = e.button === lastClick.button && now - lastClick.at < 400 && Math.hypot(x-lastClick.x, y-lastClick.y) < 5;
    lastClick = { at: now, x, y, button: e.button, count: repeated ? Math.min(3, lastClick.count+1) : 1 };
    canvas.value.focus();
    canvas.value.setPointerCapture((e as PointerEvent).pointerId);
  }
  const wheelMode = e.type === "wheel" ? (e as WheelEvent).deltaMode : 0;
  const wheelScaleX = wheelMode === 1 ? 16 : wheelMode === 2 ? width : 1;
  const wheelScaleY = wheelMode === 1 ? 16 : wheelMode === 2 ? height : 1;
  input({
    kind: "pointer",
    event:
      e.type === "pointerdown"
        ? "mousePressed"
        : e.type === "pointerup"
          ? "mouseReleased"
          : e.type === "wheel"
            ? "mouseWheel"
            : "mouseMoved",
    x,
    y,
    button:
      e.type === "wheel" || e.button < 0
        ? "none"
        : e.button === 2
          ? "right"
          : e.button === 1
            ? "middle"
            : "left",
    buttons: e.buttons & 7,
    modifiers: modifiers(e),
    clickCount:
      e.type === "pointerdown" || e.type === "pointerup" ? lastClick.count : 0,
    deltaX: e.type === "wheel" ? Math.max(-10000, Math.min(10000, (e as WheelEvent).deltaX * wheelScaleX)) : 0,
    deltaY: e.type === "wheel" ? Math.max(-10000, Math.min(10000, (e as WheelEvent).deltaY * wheelScaleY)) : 0,
  });
}
function key(e: KeyboardEvent): void {
  if (!control.value || !props.enabled || e.isComposing) return;
  e.preventDefault();
  e.stopPropagation();
  const v = { key: e.key, code: e.code };
  if (e.type === "keydown") pressed.set(e.code, v);
  else pressed.delete(e.code);
  input({
    kind: "key",
    event: e.type === "keydown" ? "keyDown" : "keyUp",
    ...v,
    modifiers: modifiers(e),
    repeat: e.repeat,
  });
}
function sendText(): void {
  if (!text.value) return;
  input({ kind: "text", text: text.value });
  text.value = "";
}
function hidden(): void {
  if (document.hidden) relinquish();
}
watch(
  () => props.enabled,
  (enabled) => {
    if (!enabled) { relinquish(); leaveMaximized(); }
  },
);
watch(fit, active => {
  cancelWheel();
  lastFit = "";
  if (active) scheduleFit();
  else {
    clearTimeout(fitTimer);
    if (control.value && allowFit.value) send({ type: "viewport", size: null });
  }
});
watch(()=>cdp?.stamp.value,()=>{if(lease&&!lease.current()){retire();connected.value=control.value=false;note.value="接続先が変わりました。再接続してください";}});
watch(connected, active => { if (!active) leaveMaximized(); });
watch([connected, control, allowFit], ([connected, control, allowed]) => {
  if (!connected || !control) cancelWheel();
  if (!connected || !control || !allowed) {
    fit.value = false;
    clearTimeout(fitTimer);
    lastFit = "";
  }
});
onMounted(() => {
  connect();
  resizeObserver = new ResizeObserver(entries => {
    const entry = entries.find(entry => entry.target === screen.value);
    if (entry) viewportSize = { width: entry.contentRect.width, height: entry.contentRect.height };
    scheduleFit();
  });
  if (screen.value) resizeObserver.observe(screen.value);
  document.addEventListener("visibilitychange", hidden);
  window.addEventListener("blur", relinquish);
});
onBeforeUnmount(() => {
  clearTimeout(reconnectTimer);
  relinquish();
  ++generation;
  retire();
  clearTimeout(fitTimer);
  resizeObserver?.disconnect();
  socket.value?.close();
  document.removeEventListener("visibilitychange", hidden);
  window.removeEventListener("blur", relinquish);
});
</script>

<template>
  <section ref="surface" class="desktop-cdp" :class="{ 'soda-viewport-maximized': maximized, connected, 'info-open': infoOpen }" :popover="maximized ? 'manual' : undefined" tabindex="-1" data-desktop-cdp @keydown.capture="maximizeKey" @keyup.capture="maximizeKey">
    <header>
      <strong>VSCode Desktop · 実験版</strong><span>{{ title }}</span>
    </header>
    <div v-if="devices.length" class="toolbar connection-tools">
      <select v-model="selectedDevice" aria-label="登録済みの共有元" :disabled="!enabled || connected">
        <option v-for="device in devices" :key="device.id" :value="device.id">
          {{ device.title }}{{ !device.online ? '（オフライン）' : device.busy ? '（使用中・停止処理中）' : '（接続可能）' }}
        </option>
      </select>
      <button data-assistant-action :disabled="!enabled || connected || !selected?.online || selected.busy" @click="attachRegistered">接続</button>
      <button data-assistant-action :disabled="!enabled || !selected || !!forgetting" @click="focusSurface(); send({ type: 'forget', deviceId: selectedDevice })">登録を解除</button>
    </div>
    <p v-if="machineLabel" class="connection-tools">接続先: {{ machineLabel }}</p>
    <p v-if="remote && !launcherAvailable && socket?.readyState === 1" class="connection-tools">この接続では自動起動を利用できません。共有するPCで先に共有元を登録してください。</p>
    <div v-if="launcherAvailable" class="connection-tools launcher-panel">
      <div class="toolbar">
        <button data-assistant-action :disabled="!enabled || connected || launchPending || launcherBusy || socket?.readyState !== 1" @click="launchWindows">VSCodeを起動・接続</button>
        <button data-assistant-action :disabled="!enabled || connected || launchPending || socket?.readyState !== 1" @click="refreshLaunchTargets">一覧を更新</button>
      </div>
      <p>このタブ内でVSCodeの起動・接続・終了まで完結します。タブを閉じるだけではVSCodeは終了せず、再度タブを開いて再接続できます。</p>
      <p v-if="launcherBusy && !connected && !launchPending">起動・接続処理が使用中です。終了を待ってください。</p>
      <div v-if="launchTargets.length > 0 && !connected" class="toolbar">
        <select v-model="launchTarget" aria-label="接続可能なVSCode" :disabled="launchPending">
          <option v-for="target in launchTargets" :key="target.id" :value="target.id">{{ target.title || target.id }}</option>
        </select>
        <button data-assistant-action :disabled="!enabled || launchPending || !launchTarget || socket?.readyState !== 1" @click="connectLaunched">選択したVSCodeに接続</button>
      </div>
    </div>
    <details v-if="!remote && launcherAvailable && !connected" class="connection-tools manual-invite">
      <summary>手動コマンドで共有元を接続（上級者向け）</summary>
      <label class="fit-toggle"><input v-model="remember" type="checkbox" />共有元を登録する（次回は一覧から接続）</label>
      <button data-assistant-action :disabled="!enabled || socket?.readyState !== 1" @click="focusSurface(); relinquish(); send({ type: 'invite' });">接続コマンドを発行</button>
    </details>
    <label v-if="!remote && !launcherAvailable" class="fit-toggle connection-tools"><input v-model="remember" type="checkbox" />共有元を登録する（次回は一覧から接続）</label>
    <div class="toolbar viewer-toolbar" :class="{ 'toolbar-collapsed': toolbarCollapsed && connected }">
      <div v-show="!toolbarCollapsed || !connected" class="viewer-toolbar-content">
      <button data-assistant-action
        v-if="!remote && !launcherAvailable"
        class="connection-tools"
        :disabled="!enabled || socket?.readyState !== 1"
        @click="
          focusSurface();
          relinquish();
          send({ type: 'invite' });
        "
      >
        共有元を接続
      </button>
      <button data-assistant-action
        v-if="connected && allowInput"
        :disabled="!enabled"
        @click="
          release();
          send({ type: 'control', enabled: !control });
        "
      >
        {{ control ? "閲覧に戻る" : "操作する" }}
      </button>
      <button data-assistant-action
        v-if="connected || invitation || launchPending"
        @click="disconnectAndStop"
      >
        {{ launcherAvailable && connected ? "切断（VSCode終了）" : "共有を停止" }}
      </button>
      <button data-assistant-feature v-if="connected" :aria-expanded="infoOpen" @click="infoOpen = !infoOpen">情報・設定</button>
      <button data-assistant-action v-if="connected" :disabled="!enabled" title="ブラウザのタブ内全体へ最大化。Escでも元に戻せます"
        :aria-pressed="maximized" @click="toggleMaximize">{{ maximized ? '元に戻す' : '最大化' }}</button>
    <label v-if="control && allowFit" class="fit-toggle" title="Windows側で開いている同じVSCodeのレイアウトも変わります"><input v-model="fit" type="checkbox" />表示領域に合わせる</label>
      <button data-assistant-action v-if="!socket || socket.readyState === 3" :disabled="!enabled" @click="connect">再接続</button>
      </div>
      <button data-assistant-feature v-if="connected" type="button" class="viewer-collapse-button" :aria-expanded="!toolbarCollapsed"
        :aria-label="toolbarCollapsed ? '操作バーを表示' : '操作バーを畳む'"
        :title="toolbarCollapsed ? '操作バーを表示' : '操作バーを畳む'"
        @click="toggleToolbar">{{ toolbarCollapsed ? '▾' : '▴' }}</button>
    </div>
    <p role="status" class="cdp-status">{{ note }}</p>
    <p class="scale-note">表示: 等倍（1:1）</p>
    <p v-if="connected && allowInput && !enabled" class="connection-tools">画面内をクリックすると操作を再開できます。</p>
    <p v-if="connected && !allowFit" class="connection-tools">表示領域への追従は共有元で許可されていません。再接続時に --allow-input --allow-fit を付けてください。</p>
    <textarea v-if="invitation" readonly :value="invitation" aria-label="Windows側の接続コマンド" />
    <div ref="screen" class="screen" :class="{ fitting: fit && allowFit && control }" data-desktop-screen>
      <canvas
        ref="canvas"
        tabindex="0"
        aria-label="VSCodeの遠隔画面"
        :class="{ controlling: control }"
        :style="{ width: `${sourceSize.width}px`, height: `${sourceSize.height}px` }"
        @pointerdown="pointer"
        @pointerup="pointer"
        @pointermove="pointer"
        @pointercancel="pointer"
        @wheel="pointer"
        @contextmenu.prevent
        @keydown="key"
        @keyup="key"
        @blur="release"
      />
    </div>
    <div v-if="control" class="viewer-input" :class="{ 'input-collapsed': inputCollapsed }">
    <form v-show="!inputCollapsed" @submit.prevent="sendText">
      <input
        ref="textInput"
        v-model="text"
        maxlength="8192"
        aria-label="日本語・文字列入力"
        placeholder="日本語などをここで変換して送信"
      /><button data-assistant-action :disabled="!enabled">文字を送る</button>
    </form>
    <button data-assistant-feature type="button" class="viewer-collapse-button" :aria-expanded="!inputCollapsed"
      :aria-label="inputCollapsed ? '文字入力欄を表示' : '文字入力欄を畳む'"
      :title="inputCollapsed ? '文字入力欄を表示' : '文字入力欄を畳む'"
      @click="toggleTextInput">{{ inputCollapsed ? '▴' : '▾' }}</button>
    </div>
  </section>
</template>

<style scoped>
.desktop-cdp {
  position: relative;
  display: flex;
  flex-direction: column;
  box-sizing: border-box;
  background: var(--soda-bg, #1e1f29);
  color: var(--soda-fg, #f8f8f2);
  padding: 12px 16px;
  gap: 10px;
  font: 13px system-ui, sans-serif;
  overflow: auto;
}
.desktop-cdp.connected:not(.info-open) header,
.desktop-cdp.connected:not(.info-open) .connection-tools,
.desktop-cdp.connected:not(.info-open) .scale-note {
  display: none;
}
.desktop-cdp.connected .cdp-status {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip-path: inset(50%);
  white-space: nowrap;
}
.desktop-cdp.soda-viewport-maximized {
  padding: 0;
  gap: 0;
  border: 0;
}
.desktop-cdp.soda-viewport-maximized > .screen {
  position: absolute;
  inset: 0;
  border-radius: 0;
  border: 0;
}
.desktop-cdp.soda-viewport-maximized > :where(:not(.screen)) {
  position: relative;
  z-index: 2;
  background: color-mix(in srgb, var(--soda-menu-bg, #282a36) 92%, transparent);
}
.desktop-cdp.soda-viewport-maximized > .toolbar {
  align-self: flex-end;
  margin: 10px;
  padding: 6px 10px;
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 9px;
  backdrop-filter: blur(6px);
  z-index: 3;
  max-width: calc(100% - 32px);
}
.desktop-cdp.soda-viewport-maximized > .viewer-input {
  position: absolute;
  left: 10px;
  right: 10px;
  bottom: 10px;
  padding: 6px 8px;
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 9px;
  backdrop-filter: blur(6px);
}
.desktop-cdp.soda-viewport-maximized > .viewer-input form {
  padding: 2px;
}
.viewer-toolbar-content {
  display: contents;
}
.viewer-collapse-button {
  width: 30px;
  height: 30px;
  min-width: 30px;
  min-height: 30px;
  padding: 0;
  flex: 0 0 30px;
}
.desktop-cdp > .viewer-toolbar.toolbar-collapsed {
  position: absolute;
  top: 10px;
  right: 10px;
  margin: 0;
  padding: 3px;
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 8px;
  background: color-mix(in srgb, var(--soda-menu-bg, #282a36) 92%, transparent);
  z-index: 3;
}
.viewer-input {
  display: flex;
  align-items: center;
  gap: 6px;
}
.viewer-input form {
  flex: 1;
  min-width: 0;
}
.desktop-cdp > .viewer-input.input-collapsed {
  position: absolute;
  left: auto;
  right: 10px;
  bottom: 10px;
  padding: 3px;
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 8px;
  background: color-mix(in srgb, var(--soda-menu-bg, #282a36) 92%, transparent);
}
header,
.toolbar,
form {
  display: flex;
  gap: 8px;
  flex-wrap: wrap;
  align-items: center;
}
header {
  padding-bottom: 8px;
  border-bottom: 1px solid var(--soda-menu-border, #44475a);
}
header span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.toolbar {
  padding: 8px 10px;
  border-radius: 10px;
  background: var(--soda-menu-bg, #282a36);
  border: 1px solid var(--soda-menu-border, #44475a);
}
p {
  margin: 0;
  font-size: 12.5px;
  line-height: 1.5;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 78%, transparent);
}
button,
select,
input,
textarea {
  font: inherit;
  font-size: 12.5px;
  color: var(--soda-fg, #f8f8f2);
  background: var(--soda-bg, #1e1f29);
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 7px;
  padding: 5px 10px;
}
button,
select {
  min-height: 32px;
}
button {
  cursor: pointer;
  white-space: nowrap;
}
button:hover:not(:disabled) {
  background: var(--soda-menu-hover-bg, #343746);
  border-color: color-mix(in srgb, var(--soda-accent, #62d8bd) 45%, var(--soda-menu-border));
}
button:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
select {
  max-width: 100%;
}
textarea {
  width: 100%;
  min-height: 85px;
  box-sizing: border-box;
}
input {
  flex: 1;
  min-width: 160px;
  min-height: 32px;
}
.fit-toggle {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
}
.fit-toggle input {
  flex: none;
  min-width: 0;
  min-height: 0;
  padding: 0;
}
.screen {
  flex: 1;
  min-width: 0;
  min-height: 100px;
  overflow: auto;
  display: flex;
  align-items: flex-start;
  justify-content: flex-start;
  background: #0d0e14;
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 10px;
}
.screen.fitting {
  overflow: hidden;
}
canvas {
  display: block;
  flex: none;
  margin: auto;
  outline: none;
}
.controlling {
  touch-action: none;
  cursor: crosshair;
}
.controlling:focus {
  outline: 2px solid var(--soda-accent, #62d8bd);
}
</style>
