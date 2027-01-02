<script setup lang="ts">
import {DESKTOP_FOLDERS_PROTOCOL} from "@sodashitsu/protocol";
import {DesktopSourceIdle} from "@sodashitsu/client-core/desktop/DesktopSourceIdle";
import {DESKTOP_FILE_CHECKPOINTS_PROTOCOL} from "@sodashitsu/protocol";
import {DesktopEndpointAgentPeers,DesktopEndpointAgentTicket,DesktopEndpointAgentError,parseDesktopAgentGrant} from "@sodashitsu/protocol";
import {DesktopProtectedFilesReady,DesktopProtectedFailure,desktopProtectedFailureMessage,DesktopSigninRequired,desktopFeaturesProtocol} from "@sodashitsu/protocol";
import {DESKTOP_SHARED_CLIPBOARD_PROTOCOL} from "@sodashitsu/protocol";
import {DESKTOP_SHARED_CURSOR_PROTOCOL} from "@sodashitsu/protocol";
import {DESKTOP_SHARED_MICROPHONE_PROTOCOL} from "@sodashitsu/protocol";
import {DESKTOP_SHARED_PROTECTED_PROTOCOL} from "@sodashitsu/protocol";
import DesktopEndpointPairing from "./DesktopEndpointPairing.vue";
import {DESKTOP_NATIVE_PLATFORM_PROTOCOL,supportsDesktopInput,type DesktopInputCapabilities} from "@sodashitsu/protocol";
import { DESKTOP_SHARED_RESOLUTION_PROTOCOL, DESKTOP_MICROPHONE_OPUS_FEATURE, DESKTOP_SHARED_AUDIO_PROTOCOL, DESKTOP_MICROPHONE_PROTOCOL } from "@sodashitsu/protocol";
import { DesktopMicrophoneClient, type MicrophoneState } from "../desktop/microphoneClient.js";
import {DESKTOP_SHARED_DATAGRAM_PROTOCOL,DESKTOP_SHARED_NATIVE_PROTOCOL,DESKTOP_SHARED_PROTOCOL,DESKTOP_PROTECTED_PROTOCOL} from "@sodashitsu/protocol";
import {DESKTOP_VIRTUAL_DISPLAY_PROTOCOL,DESKTOP_NATIVE_CODEC_PROTOCOL,isDesktopNativeStream,type DesktopNativeCodec} from "@sodashitsu/protocol";

import "./viewportMaximize.css";
import { NativeDesktopKey } from "../injection.js";
import type { DesktopLease } from "../../../../../candidate/native-desktop-port";
import { shallowRef, computed, inject, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  decodeDesktopFrame,
  DESKTOP_IME_PROTOCOL,
  DESKTOP_INPUT_PROTOCOL,
  DESKTOP_CURSOR_PROTOCOL,
  isDesktopCursor,
  decodeDesktopCursor,
  DESKTOP_NATIVE_RATE_PROTOCOL,
  DESKTOP_VIDEO_LANE_PROTOCOL, DESKTOP_IMAGE_LANE_PROTOCOL,
  DESKTOP_NATIVE_VIDEO_PROTOCOL,
  DESKTOP_NATIVE_VIDEO_PIPELINE_PROTOCOL,
  DESKTOP_AUDIO_PROTOCOL,DesktopNativeAudioStatus,isDesktopAudio,
  DesktopNativeVideoStats,DESKTOP_DATAGRAM_PROTOCOL,DesktopNativeFrameNotice,
  isExtendedDesktopInput,
  DesktopFrameChain,
  RemoteDesktopInput,
  DesktopReady,
  type DesktopFrameInfo,
  isDesktopMediaChunk,
  DesktopMediaStatus,
  DesktopMediaStream,
  DesktopMediaSignal,
  DesktopClipboardResult,
  DESKTOP_CLIPBOARD_LIMIT,
} from "@sodashitsu/protocol";

import {monitorPointer,monitorViewport,monitorWindowUrl,type MonitorWindowLaunch} from "../desktop/monitorWindow.js";
import DesktopFiles from "./DesktopFiles.vue";
import DesktopNativeTransfer from "./DesktopNativeTransfer.vue";
import {DesktopFileClient} from "../desktop/fileClient.js";
import {DESKTOP_NATIVE_ADAPTIVE_PROTOCOL,DesktopNativeProfilePending,DESKTOP_MONITORS_PROTOCOL,desktopMonitorAt,type DesktopMonitorLayout,DESKTOP_FILES_PROTOCOL} from "@sodashitsu/protocol";
import {DesktopRichClipboardClient,readRichClipboard,writeRichClipboard} from "../desktop/richClipboard.js";
import {DESKTOP_RICH_CLIPBOARD_PROTOCOL,type DesktopClipboardBundle} from "@sodashitsu/protocol";
import {DesktopNativeAudioReceiver} from "../desktop/nativeAudioReceiver.js";
import { DesktopCursorRenderer } from "../desktop/cursor.js";
import { DesktopEscape, DesktopButtons, DesktopModifiers, DesktopInputSender } from "../desktop/input.js";
import { imeKeyCode, type ImeKeyCode } from "../desktop/ime.js";
import { DesktopMediaReceiver, ImageQualityController } from "../desktop/mediaReceiver.js";
import { chooseMaximumDisplayMode, sameDisplay, type DisplaySize } from "../desktop/display.js";
import { renderDesktopUpdate } from "../desktop/render.js";
import {
  loadSettings,hasSettings,monitorSettingsKey,
  saveSettings,
  loadViewerPreferences, saveViewerPreferences, normalizeViewerPreferences,
  normalizeSettings,
  presets,
  type ConnectionSettings,
} from "../desktop/settings.js";

const props = defineProps<{ machineId: string; label: string; embedded?: boolean; monitorWindow?: MonitorWindowLaunch }>();
// This native lane has no endpoint side channels. Keep the existing UI's
// capability-dependent paths inert until such a lane is explicitly provided.
const desktopSockets={encrypted:false,dispose(){},open(_url:URL,_protocol:string):WebSocket{throw Error("desktop lane unavailable");}};
const nativeCapabilities={endpoint:false,shared:false,protected:false,virtual:false,agent:true,delta:false,cursor:false,keyframe:false} as const;
const endpointEncrypted=ref(false);
const endpointAgentAvailable=ref(false),endpointAgentPeers=ref<{fingerprint:string;label:string}[]>([]),endpointAgentSelected=ref(""),endpointAgentNotice=ref(""),endpointAgentBusy=ref(false);
function usePlainDesktop(){stop();endpointEncrypted.value=false;connect();}
const desktopPort=inject(NativeDesktopKey,undefined);
let desktopLease:DesktopLease|undefined;
const emit = defineEmits<{ close: [] }>();
const infoOpen = ref(false);
const toolbarCollapsed = ref(false), inputCollapsed = ref(false);
const textInput = ref<HTMLInputElement>();
const secureDesktop = ref(false);
const signinOffer=ref<ReturnType<typeof DesktopSigninRequired.parse>>(),signinSession=ref(false);
function grantSignin(control:boolean){
  const offer=signinOffer.value;
  if(!endpointEncrypted.value||!offer||control&&!offer.allowInput)return;
  signinOffer.value=undefined;signinSession.value=true;
  status.value="Windowsのサインイン画面に接続中";
  send({type:"signin_grant",id:offer.id,control});
}
const platformBackend=ref<"linux-portal"|"linux-x11"|"macos-sck">(),inputCapabilities=ref<DesktopInputCapabilities>();
const platformIdle=ref(false),platformIdleCounter=ref(0);let sourceIdle=new DesktopSourceIdle();
let controlPending=false,controlCancelled=false;
const protectedMode=ref<"elevated-default"|"elevated-uac">();
const elevatedScreen=ref(false), sharedScreen=ref(false),sharedProtectedAvailable=ref(false),sharedVirtualAvailable=ref(false),protectedFilesAvailable=ref(false),sharedCursorScreen=ref(false),sharedCursorAvailable=ref(false),sharedClipboardScreen=ref(false),sharedClipboardAvailable=ref(false),sharedDeltasScreen=ref(false),sharedDeltasAvailable=ref(false),sharedMonitorsScreen=ref(false),sharedMonitorsAvailable=ref(false);
const imeKeys = ref(false);
const extendedInput = ref(false);
async function toggleToolbar() {
  toolbarCollapsed.value = !toolbarCollapsed.value;
  if (toolbarCollapsed.value) infoOpen.value = false;
  await nextTick();
  (control.value ? canvas.value : windowElement.value)?.focus({preventScroll:true});
}
async function toggleTextInput() {
  inputCollapsed.value = !inputCollapsed.value;
  await nextTick();
  const target = control.value ? (inputCollapsed.value ? canvas.value : textInput.value) : windowElement.value;
  target?.focus({preventScroll:true});
}
const canvas = ref<HTMLCanvasElement | null>(null);
const screenElement = ref<HTMLElement | null>(null);
const screenSize = ref<DisplaySize>({ width: 0, height: 0 });
const maximumDisplay = ref(false),
  displayModes = ref<DisplaySize[]>([]);
let displayObserver: ResizeObserver | undefined,
  displayTimer: ReturnType<typeof setTimeout> | undefined,
  requestedDisplay: DisplaySize | undefined;
function scheduleDisplay() {
  clearTimeout(displayTimer);
  if (!maximumDisplay.value || !ready.value || !screenElement.value) return;
  displayTimer = setTimeout(() => {
    if (!maximumDisplay.value || !ready.value || dead || !screenElement.value) return;
    const mode = chooseMaximumDisplayMode(displayModes.value);
    if (!mode || sameDisplay(mode, activeSettings.value?.display)) return;
    requestedDisplay = mode;
    connect();
  }, 700);
}
function toggleDisplay() {
  if (maximumDisplay.value) scheduleDisplay();
  else {
    requestedDisplay = undefined;
    connect();
  }
}
const status = ref("接続中"),
  error = ref(""),
  ready = ref(false),
  connected = ref(false),
  control = ref(false),
  allowed = ref(false),
  directAudioAllowed = ref(false),
  directAudioActive = ref(false),
  directAudioStatus = ref<string>("stopped"),
  directAudioChunks = ref(0),
  title = ref(""),
  synthetic = ref(false);
const agentActive = ref(false),
  agentTicket = ref(""),
  agentExpires = ref(0);
const preferenceTarget=props.monitorWindow?.independent?monitorSettingsKey(props.machineId,props.monitorWindow.monitor):props.machineId;
const savedSettings = props.monitorWindow?.independent&&hasSettings(preferenceTarget)?loadSettings(preferenceTarget):props.monitorWindow?.settings ?? loadSettings(preferenceTarget);
const savedViewerPreferences = loadViewerPreferences(preferenceTarget);
const preferredTransport = ref(savedViewerPreferences.transport);
const deltas = ref(false),
  colorMode = ref<"full"|"rgb565"|"rgb332"|"gray16">("full"),
  showCursor = ref(true);
const width = ref(savedSettings.width),
  fps = ref(savedSettings.fps),
  quality = ref(savedSettings.quality),
  text = ref(""),
  fit = ref(savedViewerPreferences.fit),
  maximized = ref(false);
const info = ref<DesktopFrameInfo | null>(null),
  stats = ref({ fps: 0, mbps: 0, ackP95Ms: 0 }),
  drawMs = ref(0),
  inputAckMs = ref(0),
  rendered = ref(0);
const independentScreen=ref(props.monitorWindow?.independent===true),independentAvailable=ref(false);
const localMonitor=ref(props.monitorWindow?.monitor??""),monitorWindowNotice=ref("");
const crop=computed(()=>independentScreen.value?undefined:monitorViewport(monitorLayout.value,localMonitor.value));
const canOpenMonitor=computed(()=>independentScreen.value?!!monitorLayout.value?.monitors.some(m=>m.id===localMonitor.value):!!crop.value);
const canvasScale=computed(()=>{
  const size=info.value??{width:1,height:1},area=crop.value??{width:1,height:1};
  return fit.value?Math.min(screenSize.value.width/(size.width*area.width),screenSize.value.height/(size.height*area.height)):1;
});
const canvasSize = computed(() => {
  const size=info.value??{width:1,height:1},scale=canvasScale.value;
  return {width:`${size.width*scale}px`,height:`${size.height*scale}px`,...(crop.value?{left:`${-crop.value.x*size.width*scale}px`,top:`${-crop.value.y*size.height*scale}px`}:{})};
});
const viewportSize=computed(()=>{
  const size=info.value??{width:1,height:1},area=crop.value,scale=canvasScale.value;
  return area?{width:`${size.width*area.width*scale}px`,height:`${size.height*area.height*scale}px`}:undefined;
});
function changeLocalMonitor(){releaseInputs();}
function openMonitorWindow(){
  if(!ready.value||!sharedScreen.value||!sharedMonitorsScreen.value||elevatedScreen.value||virtualScreen.value||(!independentScreen.value&&monitorLayout.value?.selected!=="all")||!canOpenMonitor.value||!activeSettings.value)return;
  const url=monitorWindowUrl({machineId:props.machineId,label:props.label,monitor:localMonitor.value,settings:activeSettings.value,cursor:sharedCursorScreen.value&&showCursor.value,clipboard:sharedClipboardScreen.value,deltas:sharedDeltasScreen.value&&deltas.value,independent:independentScreen.value},location.origin);
  window.open(url.href,"_blank","noopener,noreferrer,popup,width=1100,height=800");
  monitorWindowNotice.value="別窓で開きます。開かない場合は、このサイトのポップアップを許可してください。";
}
const adaptive = ref(false),
  dynamicQuality = ref(false),
  allowMedia = ref(false),
  allowClipboard = ref(false);
const mediaNotice = ref("");
let lastStartedMediaId: string | undefined;
function mediaStarted(id: string) {
  if (lastStartedMediaId !== id) mediaNotice.value = "";
  lastStartedMediaId = id;
}
const mediaState = ref("images"),
  mediaAudio = ref(false),
  sound = ref(false),
  requestAudio = ref(false),
  nativeVideo = ref(false),
  nativeStats = ref<DesktopNativeVideoStats|null>(null),
  mediaTransport = ref<"auto" | "relay" | "native">(savedViewerPreferences.transport),
  mediaBitrate = ref(savedViewerPreferences.bitrate),
  nativeAudio=ref(false),nativeAudioState=ref(""),
  nativeDatagrams=ref(false),nativeUdp=ref(savedViewerPreferences.udp),nativeUdpActive=ref(false),
  nativeCodecs=ref(false),nativeCodecCandidates=ref<DesktopNativeCodec[]>([]),nativeCodec=ref<DesktopNativeCodec>(savedViewerPreferences.codec),nativeActualCodec=ref<DesktopNativeCodec>(),nativeRequestedCodec=ref<DesktopNativeCodec>(),nativeCodecFallback=ref(""),
  nativeAdaptive=ref(false),nativeCadence=ref(false),
  nativeMaxFps=ref(30), nativeFps=ref(savedViewerPreferences.fps),
  videoFrames = ref(0),
  videoFps = ref(0);
let videoStatsAt=0,videoStatsCount=0,mediaRequestSeq=0,soundRequestSeq=0;
const monitorLayout=ref<DesktopMonitorLayout>(),monitorDevice=ref<string>(),sharedMonitorDevice=ref<string>();
const virtualScreen=ref(false),virtualActive=ref(false),virtualMonitors=ref(false),virtualMode=ref('');let virtualPhysicalSwitch=false;
function joinVirtualMode(){
 const match=/^(\d{3,4})[x×](\d{3,4})$/.exec(virtualMode.value.trim());
 const width=Number(match?.[1]),height=Number(match?.[2]);
 if(virtualMode.value.trim()&&(!match||width<320||width>4096||height<200||height>2400||width*height>8000000)){error.value="仮想画面の解像度を幅×高さ（例: 1920×1080）で指定してください。";return;}
 maximumDisplay.value=false;requestedDisplay=match?{width,height}:undefined;releaseInputs();connect();
}
if(props.monitorWindow){sharedScreen.value=true;sharedMonitorsScreen.value=true;sharedMonitorDevice.value=props.monitorWindow.independent?props.monitorWindow.monitor:"all";if(props.monitorWindow.independent)monitorDevice.value=props.monitorWindow.monitor;sharedCursorScreen.value=props.monitorWindow.cursor;sharedClipboardScreen.value=props.monitorWindow.clipboard;sharedDeltasScreen.value=props.monitorWindow.deltas;}

function changeVirtualScreen(){virtualPhysicalSwitch=false;if(virtualScreen.value){elevatedScreen.value=false;if(!sharedVirtualAvailable.value)sharedScreen.value=false;independentScreen.value=false;sharedMonitorDevice.value=undefined;}monitorDevice.value=undefined;maximumDisplay.value=false;requestedDisplay=undefined;releaseInputs();connect();const el=canvas.value;el?.getContext("2d")?.clearRect(0,0,el.width,el.height);}
function changeSharedScreen(){sharedMonitorDevice.value=undefined;if(sharedScreen.value){if(!sharedProtectedAvailable.value)elevatedScreen.value=false;if(!sharedVirtualAvailable.value)virtualScreen.value=false;}monitorDevice.value=undefined;maximumDisplay.value=false;requestedDisplay=undefined;releaseInputs();connect();const el=canvas.value;el?.getContext("2d")?.clearRect(0,0,el.width,el.height);}
function joinSharedMonitor(){monitorDevice.value=sharedMonitorDevice.value?.trim()||undefined;changeMonitor();}
function changeIndependent(){if(independentScreen.value&&!monitorDevice.value)monitorDevice.value="all";sharedMonitorDevice.value=monitorDevice.value;maximumDisplay.value=false;requestedDisplay=undefined;releaseInputs();connect();}
function changeSharedMonitors(){monitorDevice.value=undefined;changeMonitor();}
function changeSharedDeltas(){releaseInputs();connect();const el=canvas.value;el?.getContext("2d")?.clearRect(0,0,el.width,el.height);}
function changeSharedClipboard(){releaseInputs();connect();const el=canvas.value;el?.getContext("2d")?.clearRect(0,0,el.width,el.height);}
function changeSharedCursor(){releaseInputs();connect();const el=canvas.value;el?.getContext("2d")?.clearRect(0,0,el.width,el.height);}
function changeElevatedScreen(){freshControlRequired.value=true;virtualPhysicalSwitch=false;if(elevatedScreen.value){virtualScreen.value=false;if(!sharedProtectedAvailable.value)sharedScreen.value=false;}monitorDevice.value=undefined;maximumDisplay.value=false;requestedDisplay=undefined;releaseInputs();connect();const el=canvas.value;el?.getContext("2d")?.clearRect(0,0,el.width,el.height);}
function resetMonitor(){monitorDevice.value=undefined;changeMonitor();}
function changeMonitor(){if(virtualScreen.value){const selected=monitorDevice.value;if(!selected||selected==="all"||selected===monitorLayout.value?.selected)return;virtualScreen.value=false;virtualMode.value="";virtualPhysicalSwitch=true;if(sharedScreen.value){sharedMonitorsScreen.value=true;sharedMonitorDevice.value=selected;if(independentAvailable.value)independentScreen.value=true;}}if(!props.monitorWindow)localMonitor.value="";if(sharedScreen.value&&sharedMonitorsScreen.value)sharedMonitorDevice.value=monitorDevice.value;maximumDisplay.value=false;requestedDisplay=undefined;releaseInputs();connect();}
const virtualNativeDragRequested=ref(false),virtualNativeDragReady=ref(false);
function changeVirtualNativeDrag(){releaseInputs();connect();}
const nativeTransferSourceAllowed=computed(()=>!virtualScreen.value&&!virtualActive.value||virtualScreen.value&&virtualActive.value&&virtualNativeDragRequested.value&&virtualNativeDragReady.value&&!virtualMonitors.value);
const nativeTransfer=ref<InstanceType<typeof DesktopNativeTransfer>>(),fileGranted=ref(false);let nativePointerId:number|undefined;
const fileClient=shallowRef<DesktopFileClient>(),filePanel=ref<InstanceType<typeof DesktopFiles>>(),durableFileCheckpoints=ref(false),durableFolderCheckpoints=ref(false),fileCheckpoints=ref(false),folderCheckpoints=ref(false),foldersCap=ref(false),filesCap=ref(false),filesReady=ref(false);let fileSocket:WebSocket|undefined;
function resetFiles(){nativeTransfer.value?.stop();fileGranted.value=false;fileClient.value?.stop();fileClient.value=undefined;const socket=fileSocket;fileSocket=undefined;socket?.close();filesCap.value=filesReady.value=durableFolderCheckpoints.value=durableFileCheckpoints.value=fileCheckpoints.value=folderCheckpoints.value=foldersCap.value=false;}
function dropFiles(event:DragEvent){const data=event.dataTransfer;if(!data||!data.files.length&&!data.items.length)return;if(!filePanel.value){error.value="接続先でファイル共有フォルダを設定し、ファイル転送を許可してください";return;}void filePanel.value.handleDrop(data);}
const richClipboard=ref(false),richPipeReady=ref(false),richBusy=ref(false),richSyncMode=ref(false);
let richClient:DesktopRichClipboardClient|undefined,richSocket:WebSocket|undefined,richSeq=0,lastRichLocal="",lastRichRemote="";
const clipboardGranted = ref(false),
  clipboardText = ref(""),
  clipboardSync = ref(false),
  clipStartPending = ref(false),
  clipboardNotice = ref("");
let receiver: DesktopMediaReceiver | undefined,
  qualityController: ImageQualityController | undefined,
  sourceCanvas = document.createElement("canvas"),
  clipSeq = 0,
  clipBusy = false,
  clipIntent = 0,
  clipSyncGeneration = 0,
  lastClipboard = "";
const clipGrants: {intent:number; enabled:boolean}[] = [];
const clipWanted = ref(false);
const clipWaits = new Map<
  number,
  {
    resolve(value: string | undefined): void;
    reject(error: Error): void;
    timer: ReturnType<typeof setTimeout>;
    operation: "read" | "write";
  }
>();
function cancelRichFromUi(){windowElement.value?.focus({preventScroll:true});clipboardSync.value=false;cancelRichTransfer();}
function cancelRichTransfer(){richSeq++;richClient?.cancel();richBusy.value=false;}
function resetRichClipboard(){
  cancelRichTransfer();richClient?.stop();richClient=undefined;const pipe=richSocket;richSocket=undefined;pipe?.close();
  richClipboard.value=richPipeReady.value=false;if(richSyncMode.value)clipboardSync.value=false;richSyncMode.value=false;lastRichLocal=lastRichRemote="";
}
function clearClipboard() {
  clipIntent++; clipSyncGeneration++; clipBusy=false; clipWanted.value=false; clipStartPending.value=false;
  cancelRichTransfer();lastRichLocal=lastRichRemote="";
  clipboardSync.value = false;
  clipboardGranted.value = false;
  for (const wait of clipWaits.values()) {
    clearTimeout(wait.timer);
    wait.reject(new Error("クリップボード共有は終了しました"));
  }
  clipWaits.clear();
}
function clipboard(operation: "read" | "write", text?: string): Promise<string | undefined> {
  if (!clipboardGranted.value || !ready.value || (text?.length ?? 0) > DESKTOP_CLIPBOARD_LIMIT)
    return Promise.reject(
      new Error("クリップボード共有が許可されていないか、文字数が上限を超えています"),
    );
  return new Promise((resolve, reject) => {
    const id = ++clipSeq,
      timer = setTimeout(() => {
        clipWaits.delete(id);
        send({type:"clipboard",id,operation:"cancel"});
        reject(new Error("クリップボードの応答がありません"));
      }, 2000);
    clipWaits.set(id, { resolve, reject, timer, operation });
    if (!send({
      type: "clipboard",
      id,
      operation,
      ...(operation === "write" ? { text: text ?? "" } : {}),
    })) { clearTimeout(timer); clipWaits.delete(id); reject(new Error("送信できません")); }
  });
}
async function transferClipboard(operation: "read" | "write") {
  const version=epoch,intent=clipIntent,owner=ws;
  const current=()=>version===epoch&&intent===clipIntent&&owner===ws&&clipboardGranted.value;
  try {
    const value = await clipboard(operation, clipboardText.value);
    if(!current())return;
    if (operation === "read") clipboardText.value = value ?? "";
    clipboardNotice.value = operation === "read" ? "共有元から取得しました" : "共有元へ送りました";
  } catch (e) {
    if(current())clipboardNotice.value = e instanceof Error ? e.message : "転送できません";
  }
}
const richActive=(owner:DesktopRichClipboardClient,version:number,request:number)=>!dead&&version===epoch&&request===richSeq&&owner===richClient&&clipboardGranted.value&&richClipboard.value&&richPipeReady.value&&document.hasFocus()&&!document.hidden;
async function richHash(value:DesktopClipboardBundle){const hash=await crypto.subtle.digest("SHA-256",new TextEncoder().encode(JSON.stringify(value)));return Array.from(new Uint8Array(hash),v=>v.toString(16).padStart(2,"0")).join("");}
async function transferRichClipboard(operation:"read"|"write"){
  const owner=richClient;if(!owner||richBusy.value||clipboardSync.value)return;const version=epoch,request=++richSeq;windowElement.value?.focus({preventScroll:true});richBusy.value=true;
  try{
    if(operation==="write"){const bundle=await readRichClipboard();if(!richActive(owner,version,request))return;await owner.write(bundle);if(richActive(owner,version,request))clipboardNotice.value="画像・書式を共有元へ送りました";}
    else{const bundle=await owner.read();if(!richActive(owner,version,request))return;const skipped=await writeRichClipboard(bundle);if(richActive(owner,version,request))clipboardNotice.value=skipped.length?"対応形式を手元へコピーしました（貼り付け非対応: "+skipped.map(v=>({"text/rtf":"RTF","text/html":"HTML","image/png":"PNG","text/plain":"テキスト"})[v]??v).join(", ")+"）":"画像・書式を手元へコピーしました";}
  }catch(e){if(version===epoch&&request===richSeq)clipboardNotice.value=e instanceof Error?e.message:"画像・書式を転送できません";}
  finally{if(request===richSeq)richBusy.value=false;}
}
async function syncRichClipboard(){
  const owner=richClient;if(!owner||richBusy.value||!clipboardSync.value||!document.hasFocus()||document.hidden)return;const version=epoch,request=++richSeq;richBusy.value=true;
  try{
    const local=await readRichClipboard(),localHash=await richHash(local);if(!richActive(owner,version,request)||!clipboardSync.value)return;
    if(localHash!==lastRichLocal){await owner.write(local);if(richActive(owner,version,request)&&clipboardSync.value){lastRichLocal=localHash;lastRichRemote=localHash;}}
    else{const remote=await owner.read(),remoteHash=await richHash(remote);if(!richActive(owner,version,request)||!clipboardSync.value)return;if(remoteHash!==lastRichRemote){
      const check=await richHash(await readRichClipboard());if(!richActive(owner,version,request)||!clipboardSync.value||check!==localHash)return;
      const skipped=await writeRichClipboard(remote);if(!richActive(owner,version,request)||!clipboardSync.value)return;lastRichRemote=remoteHash;lastRichLocal="";if(skipped.length)clipboardNotice.value="対応形式を同期しました（一部の形式はブラウザが貼り付けに対応していません）";
    }}
  }catch(e){if(version===epoch&&request===richSeq){clipboardSync.value=false;clipboardNotice.value=e instanceof Error?e.message:"画像・書式の同期が停止しました";}}
  finally{if(request===richSeq)richBusy.value=false;}
}
async function syncClipboard() {
  if(richSyncMode.value){await syncRichClipboard();return;}
  if (!clipboardSync.value || clipBusy || !document.hasFocus() || document.hidden) return;
  clipBusy = true;
  const version = epoch, intent=clipIntent, generation=clipSyncGeneration, owner=ws;
  const current=()=>version===epoch&&intent===clipIntent&&generation===clipSyncGeneration&&owner===ws&&clipboardGranted.value&&clipboardSync.value&&document.hasFocus()&&!document.hidden;
  try {
    const local = await navigator.clipboard.readText();
    if (!current()) return;
    if (local.length > DESKTOP_CLIPBOARD_LIMIT) throw new Error("クリップボードは8192文字までです");
    if (local !== lastClipboard) {
      await clipboard("write", local);
      if (!current()) return;
      lastClipboard = local;
      clipboardText.value = local;
    } else {
      const remote = (await clipboard("read")) ?? "";
      if (!current()) return;
      if (remote !== lastClipboard) {
        await navigator.clipboard.writeText(remote);
        if (current()) {
          lastClipboard = remote;
          clipboardText.value = remote;
        }
      }
    }
  } catch (e) {
    if (current()) {
      clipboardSync.value = false; clipStartPending.value=false; clipSyncGeneration++; clipBusy=false;
      clipboardNotice.value =
        e instanceof Error ? e.message : "ブラウザのクリップボード権限を確認してください";
    }
  } finally {
    if(generation===clipSyncGeneration)clipBusy = false;
  }
}
async function toggleClipboardSync() {
  if (clipboardSync.value || clipStartPending.value) {
    clipboardSync.value = false;clipStartPending.value=false;clipSyncGeneration++;clipBusy=false;cancelRichTransfer();
    return;
  }
  if(richBusy.value||clipBusy)return;
  if(richSyncMode.value&&(!richClipboard.value||!richPipeReady.value||!richClient))richSyncMode.value=false;
  const version=epoch,intent=clipIntent,ownerSocket=ws,generation=++clipSyncGeneration;
  const current=()=>version===epoch&&intent===clipIntent&&ownerSocket===ws&&generation===clipSyncGeneration&&clipboardGranted.value&&!document.hidden&&document.hasFocus();
  clipStartPending.value=true;
  try {
    if(richSyncMode.value){const version=epoch,owner=richClient,request=++richSeq;if(!owner)throw Error("画像・書式の転送経路がありません");const local=await readRichClipboard();if(!richActive(owner,version,request))return;lastRichLocal=await richHash(local);lastRichRemote="";if(!richActive(owner,version,request))return;clipboardSync.value=true;await syncRichClipboard();return;}
    const initial = await navigator.clipboard.readText();
    if (!current()) return;
    lastClipboard = initial;
    clipboardSync.value = true;
    await syncClipboard();
  } catch {
    if(current())clipboardNotice.value =
      "ブラウザのクリップボード読み取りを許可してください。HTTPSまたはlocalhostが必要です。";
  } finally {
    if(generation===clipSyncGeneration)clipStartPending.value=false;
  }
}
const codecLabel=(codec:DesktopNativeCodec|undefined)=>codec==="hevc"?"HEVC":codec==="av1"?"AV1":codec==="h264-444"?"H.264 4:4:4":"H.264";
async function requestVideo() {
  const version=epoch,request=++mediaRequestSeq;
  const settings={audio:requestAudio.value&&(mediaTransport.value!=="native"||nativeAudio.value),transport:mediaTransport.value,...(mediaTransport.value==="native"&&nativeCodecs.value?{codec:nativeCodec.value}:{}),adaptive:adaptive.value&&(!sharedScreen.value||nativeCadence.value),maxBitrateKbps:Number(mediaBitrate.value),
    ...(mediaTransport.value==="native"&&nativeDatagrams.value?{udp:nativeUdp.value}:{}),...(mediaTransport.value==="native"&&nativeMaxFps.value===60?{fps:Number(nativeFps.value)}:{})};
  if(settings.transport==="native"&&settings.audio){
    let supported=false;try{supported=await DesktopNativeAudioReceiver.supported();}catch{}
    if(dead||version!==epoch||request!==mediaRequestSeq)return;
    if(!supported){settings.audio=false;error.value="このブラウザで音声を再生できないため、映像だけを共有します";}
  }
  if(!dead&&version===epoch&&request===mediaRequestSeq)send({type:"media",enabled:true,settings});
}
function stopVideo() {
  mediaNotice.value="";lastStartedMediaId=undefined;
  mediaRequestSeq++;soundRequestSeq++;nativeAudioState.value="";mediaAudio.value=false;
  send({ type: "media", enabled: false });
  receiver?.stop();
  receiver = undefined;
  mediaState.value = "images";nativeUdpActive.value=false;
  sound.value = false;
  restoreImage();
  releaseInputs();
}
async function toggleSound() {
  const owner=receiver;if(!owner)return;const enabled=!sound.value,request=++soundRequestSeq,version=epoch;
  const current=()=>!dead&&version===epoch&&receiver===owner&&request===soundRequestSeq;
  try{await owner.sound(enabled);if(current()&&(!enabled||mediaAudio.value))sound.value=enabled;}
  catch{if(current())error.value="音声を再生できませんでした。音声の許可設定を確認してください";}
}
const clipboardTimer = setInterval(() => void syncClipboard(), 1000);
const position = ref({ x: 48, y: 56 });
const windowElement = ref<HTMLElement>();
const restoredSize = ref<{ width: number; height: number }>();
async function toggleMaximize() {
  if (!maximized.value && windowElement.value) {
    const bounds = windowElement.value.getBoundingClientRect();
    restoredSize.value = { width: bounds.width, height: bounds.height };
  }
  drag = undefined;
  maximized.value = !maximized.value;
  if (maximized.value) infoOpen.value = false;
  await nextTick();
  (control.value ? canvas.value : windowElement.value)?.focus({preventScroll:true});
}
function maximizeFromTitle(event: MouseEvent) {
  if (!(event.target as HTMLElement).closest("button")) toggleMaximize();
}
const windowStyle = computed(() =>
  maximized.value
    ? { inset: "0", width: "auto", height: "auto" }
    : {
        left: `${position.value.x}px`,
        top: `${position.value.y}px`,
        ...(restoredSize.value
          ? { width: `${restoredSize.value.width}px`, height: `${restoredSize.value.height}px` }
          : {}),
      },
);
const cursorCanvas=ref<HTMLCanvasElement>(), separateCursor=ref(false);
let cursorRenderer:DesktopCursorRenderer|undefined;
let imageSocket:WebSocket|undefined;
let videoSocket: WebSocket | undefined, videoExpected = false, videoReady = false, nativeSupported = false;
let ws: WebSocket | undefined,
  dead = false,
  epoch = 0,
  seq = 0,
  lastDrawn = 0,
  decoding = false;
let chain = new DesktopFrameChain();
let startupRetries = 0;
let sourceReconnectTimer:ReturnType<typeof setTimeout>|undefined;
const freshControlRequired=ref(false);
const inputs = new Map<number, number>();
const inputSender = new DesktopInputSender(sendInput);
const escapePress = new DesktopEscape(), mouseButtons = new DesktopButtons(), modifiers = new DesktopModifiers();
let drag: { x: number; y: number; left: number; top: number } | undefined;
function grantAgentAccess(){
  if(endpointEncrypted.value){if(!endpointAgentAvailable.value||!endpointAgentPeers.value.some(peer=>peer.fingerprint===endpointAgentSelected.value))return;windowElement.value?.focus({preventScroll:true});endpointAgentBusy.value=true;endpointAgentNotice.value="";send({type:"agent_endpoint_grant",enabled:true,recipient:endpointAgentSelected.value});}
  else send({type:"agent_grant",enabled:true});
}
function revokeAgentAccess(){endpointAgentBusy.value=false;send(endpointEncrypted.value&&endpointAgentAvailable.value?{type:"agent_endpoint_grant",enabled:false}:{type:"agent_grant",enabled:false});}
function refreshAgentPeers(){if(!endpointAgentAvailable.value)return;windowElement.value?.focus({preventScroll:true});endpointAgentBusy.value=true;endpointAgentNotice.value="";send({type:"agent_endpoint_peers"});}
function send(value: unknown): boolean {
  const message=value as {type?:unknown;enabled?:unknown}|null;
  if(!message || !["start","control","input","ack","release","stop","clipboard_grant","clipboard","audio_control"].includes(String(message.type)) || !desktopLease?.current())return false;
  if(endpointEncrypted.value&&message.type==="control"&&message.enabled===true&&(endpointAgentBusy.value||agentExpires.value))revokeAgentAccess();
  const controlMessage=message.type==="control"&&typeof message.enabled==="boolean";
  if (ws?.readyState === WebSocket.OPEN && ws.bufferedAmount < 16384){
    if(controlMessage){controlPending=message.enabled===true;controlCancelled=!controlPending;}
    try{ws.send(JSON.stringify(value));return true;}catch{if(controlMessage){controlPending=false;controlCancelled=true;}ws.close();return false;}
  }
  if(controlMessage){controlPending=false;controlCancelled=true;ws?.close();}
  return false;
}
function setClipboardGrant(enabled:boolean) {
  if(!enabled)clearClipboard();
  const intent=++clipIntent;
  if(send({type:"clipboard_grant",enabled})) { clipWanted.value=enabled; clipGrants.push({intent,enabled}); }
  else if(!enabled)ws?.close();
}

function releaseInputs() {
  nativeTransfer.value?.interrupt();
  inputSender.clear();
  mouseButtons.reset(); modifiers.reset();
  send({type:"release"});
  cursorRenderer?.clearPrediction();
}
function relinquish() {
  controlCancelled=true;
  nativeTransfer.value?.interrupt();
  inputSender.clear();
  escapePress.reset(); mouseButtons.reset(); modifiers.reset();
  if (clipboardGranted.value || clipWanted.value) setClipboardGrant(false);
  if (control.value||controlPending) send({ type: "control", enabled: false });
  control.value = false;
  cursorRenderer?.clearPrediction();
  inputs.clear();
}
const protectedMicrophone=ref(false),microphoneCodec=ref("PCM"),microphoneAvailable=ref(false),microphonePipeReady=ref(false),microphoneState=ref<MicrophoneState>("stopped");
let microphoneSocket:WebSocket|undefined,microphoneClient:DesktopMicrophoneClient|undefined;
function resetMicrophone(){protectedMicrophone.value=false;microphoneClient?.stop();microphoneClient=undefined;microphoneSocket?.close();microphoneSocket=undefined;microphoneAvailable.value=false;microphonePipeReady.value=false;microphoneState.value="stopped";}
function startMicrophone(){if(ready.value&&microphoneAvailable.value&&microphonePipeReady.value&&(!secureDesktop.value||protectedMicrophone.value&&!!protectedMode.value))void microphoneClient?.start();}
function stop(preserveCapabilities=false) {
  clearTimeout(sourceReconnectTimer);sourceReconnectTimer=undefined;
  resetMicrophone();
  signinOffer.value=undefined;signinSession.value=false;
  epoch++;
  cursorRenderer?.stop();cursorRenderer=undefined;separateCursor.value=false;
  if (clipboardGranted.value || clipWanted.value) setClipboardGrant(false);
  clearClipboard(); clipGrants.length=0;
  receiver?.stop();
  receiver = undefined;
  mediaState.value = "images";
  mediaNotice.value = "";lastStartedMediaId=undefined;
  mediaAudio.value = false;
  sound.value = false;
  nativeStats.value=null;
  if(!preserveCapabilities){sharedProtectedAvailable.value=false;sharedCursorAvailable.value=false;sharedClipboardAvailable.value=false;sharedDeltasAvailable.value=false;sharedMonitorsAvailable.value=false;independentAvailable.value=false;}
  virtualNativeDragReady.value=false;
  virtualActive.value=false;virtualMonitors.value=false;nativeVideo.value=false;nativeCodecs.value=false;nativeCodecCandidates.value=[];nativeActualCodec.value=nativeRequestedCodec.value=undefined;nativeCodecFallback.value="";nativeAdaptive.value=nativeCadence.value=false;nativeMaxFps.value=30;nativeDatagrams.value=nativeUdpActive.value=false;nativeAudio.value=false;nativeAudioState.value="";
  allowMedia.value = false;
  allowClipboard.value = false;
  directAudioAllowed.value = false;
  directAudioActive.value = false;
  directAudioStatus.value = "stopped";
  stopDirectAudioPlayer();
  relinquish();
  resetRichClipboard();resetFiles();monitorLayout.value=undefined;
  imageSocket?.close(1000,"desktop stopped");imageSocket=undefined;
  videoSocket?.close(1000, "desktop stopped"); videoSocket=undefined; videoExpected=videoReady=nativeSupported=false;
  send({type:"stop"});
  desktopLease?.release();desktopLease=undefined;
  ws?.close(1000, "desktop stopped");
  ws = undefined;
  platformBackend.value=undefined;inputCapabilities.value=undefined;
  platformIdle.value=false;sourceIdle=new DesktopSourceIdle();
  ready.value = connected.value = false;
  if (secureDesktop.value) {
    text.value = '';
    sourceCanvas.width = sourceCanvas.height = 0;
    chain = new DesktopFrameChain();
    inputs.clear();
  }
  secureDesktop.value = false;
  protectedMode.value=undefined;
  imeKeys.value = false;
  extendedInput.value = false;
  agentActive.value = false;
  agentTicket.value = "";
  endpointAgentAvailable.value=false;endpointAgentPeers.value=[];endpointAgentSelected.value="";endpointAgentNotice.value="";endpointAgentBusy.value=false;
  agentExpires.value = 0;
  info.value = null;rendered.value=lastDrawn=0;
  canvas.value?.getContext("2d")?.clearRect(0, 0, canvas.value.width, canvas.value.height);
}
function close() {
  maximumDisplay.value = false;
  clearTimeout(displayTimer);
  stop();
  emit("close");
}
const settingNotice = ref("");
const activeSettings = ref<ConnectionSettings | null>(null);
function requestedSettings(): ConnectionSettings {
  return normalizeSettings({
    width: Number(width.value),
    fps: Number(fps.value),
    quality: Number(quality.value),
    deltas: nativeCapabilities.delta && deltas.value,
    adaptive: false,
    image: { colorMode: nativeCapabilities.delta ? colorMode.value : "full", showCursor: true },
  });
}
function persistImagePreferences() {
  let value: ConnectionSettings;
  try { value = requestedSettings(); } catch { return; }
  if (!saveSettings(preferenceTarget, value)) settingNotice.value = "このブラウザに画質設定を保存できません。";
}
function persistViewerPreferences() {
  let value;
  try { value = normalizeViewerPreferences({ transport: preferredTransport.value, bitrate: Number(mediaBitrate.value), codec: nativeCodec.value, fps: Number(nativeFps.value), udp: nativeUdp.value, fit: fit.value }); } catch { return; }
  if (!saveViewerPreferences(preferenceTarget, value)) settingNotice.value = "このブラウザに動画・表示設定を保存できません。";
}
function chooseMediaTransport() { preferredTransport.value = mediaTransport.value; persistViewerPreferences(); }
watch([width, fps, quality, deltas, adaptive, colorMode, showCursor], persistImagePreferences, { flush: "sync" });
watch([mediaBitrate, nativeCodec, nativeFps, nativeUdp, fit], persistViewerPreferences, { flush: "sync" });
function preset(event: Event) {
  const name = (event.target as HTMLSelectElement).value;
  if (!Object.hasOwn(presets, name)) return;
  const value = presets[name as keyof typeof presets];
  width.value = value.width;
  fps.value = value.fps;
  quality.value = value.quality;
  deltas.value = false;
  adaptive.value = false;
  colorMode.value = "full";
  showCursor.value = true;
  (event.target as HTMLSelectElement).value = "";
}
function reconnectViewing(){freshControlRequired.value=true;connect();}
function reconnectNormalViewing(){elevatedScreen.value=false;reconnectViewing();}
function reconnectProtectedViewing(){if(!sharedProtectedAvailable.value)return;freshControlRequired.value=true;elevatedScreen.value=true;changeElevatedScreen();}
function sourceChanged(message:string){
  const exhausted=++startupRetries>3;
  maximumDisplay.value=false;requestedDisplay=undefined;text.value="";freshControlRequired.value=true;
  stop(true);
  if(exhausted){status.value="停止";error.value="画面の切替が安定しないため再接続を停止しました。閲覧で接続し直してください。";return;}
  status.value=message;error.value="";
  const reconnectEpoch=epoch;
  sourceReconnectTimer=setTimeout(()=>{sourceReconnectTimer=undefined;if(!dead&&epoch===reconnectEpoch)connect(true);},750);
}
let directAudioCtx: AudioContext | undefined;
let directAudioNextTime = 0;
function stopDirectAudioPlayer() {
  if (directAudioCtx) {
    void directAudioCtx.close().catch(() => {});
    directAudioCtx = undefined;
  }
  directAudioNextTime = 0;
}
function playDirectAudioChunk(bytes: Uint8Array) {
  if (!directAudioActive.value || bytes.length < 28) return;
  const pcm = bytes.subarray(24);
  if (pcm.length === 0 || pcm.length % 4 !== 0) return;
  directAudioChunks.value += 1;
  try {
    if (!directAudioCtx && typeof AudioContext !== "undefined") {
      directAudioCtx = new AudioContext({ sampleRate: 48000 });
      directAudioNextTime = directAudioCtx.currentTime;
    }
    if (!directAudioCtx) return;
    if (directAudioCtx.state === "suspended") void directAudioCtx.resume().catch(() => {});
    const frames = pcm.length / 4;
    const buffer = directAudioCtx.createBuffer(2, frames, 48000);
    const left = buffer.getChannelData(0);
    const right = buffer.getChannelData(1);
    const view = new DataView(pcm.buffer, pcm.byteOffset, pcm.byteLength);
    for (let i = 0; i < frames; i++) {
      left[i] = view.getInt16(i * 4, true) / 32768;
      right[i] = view.getInt16(i * 4 + 2, true) / 32768;
    }
    const src = directAudioCtx.createBufferSource();
    src.buffer = buffer;
    src.connect(directAudioCtx.destination);
    const now = directAudioCtx.currentTime;
    const startAt = Math.max(now + 0.01, directAudioNextTime);
    src.start(startAt);
    directAudioNextTime = startAt + buffer.duration;
  } catch { /* AudioContext playback is best-effort in headless environments. */ }
}
function toggleDirectAudio() {
  if (!ready.value || !directAudioAllowed.value) return;
  const next = !directAudioActive.value;
  directAudioActive.value = next;
  if (!next) stopDirectAudioPlayer();
  send({ type: "audio_control", enabled: next });
}
onBeforeUnmount(() => { stopDirectAudioPlayer(); });
function connect(automatic = false) {
  if(dead)return;
  if (automatic !== true) startupRetries = 0;
  let options: ConnectionSettings;
  try {
    options = {
      ...requestedSettings(),
      ...((maximumDisplay.value||sharedScreen.value&&virtualScreen.value&&!!virtualMode.value.trim()) && requestedDisplay ? { display: requestedDisplay } : {}),
    };
  } catch {
    settingNotice.value = "設定値を確認してください（幅320～1920、fps 1～30、JPEG品質20～90）。";
    return;
  }
  settingNotice.value = saveSettings(preferenceTarget, options)
    ? ""
    : "このブラウザに設定を保存できませんでした。今回の接続には反映します。";
  activeSettings.value = options;
  const switchingFromVirtual=virtualPhysicalSwitch;virtualPhysicalSwitch=false;
  if(ready.value||control.value||controlPending||info.value)freshControlRequired.value=true;
  stop();
  error.value = "";
  status.value = "接続中";
  title.value = "";
  synthetic.value = false;
  rendered.value = lastDrawn = 0;
  controlPending=false;controlCancelled=freshControlRequired.value;
  seq = 0;
  chain = new DesktopFrameChain();
  sourceCanvas = document.createElement("canvas");
  qualityController = new ImageQualityController(options);
  clipSeq = 0;
  videoFrames.value = 0;
  decoding = false;
  const version = epoch;
  let monitorChanged=false;
  let lease:DesktopLease;
  try { if(!desktopPort)throw Error("desktop unavailable");lease=desktopPort.open(props.machineId); }
  catch { status.value="停止";error.value="この接続先ではデスクトップ共有を利用できません。";return; }
  desktopLease=lease;
  const socket=lease.socket, url=new URL(socket.url);
  ws=socket;endpointEncrypted.value=false;socket.binaryType="arraybuffer";
  socket.onopen = () => {
    if (version === epoch && lease.current()) send({type:"start",machineId:props.machineId,
      options:{width:options.width,fps:options.fps,quality:options.quality,...(monitorDevice.value?{monitor:monitorDevice.value}:{})}});
  };
  socket.onmessage = async (event) => {
    if (dead || version !== epoch || !lease.current()) return;
    try {
      if (event.data instanceof ArrayBuffer) {
        if(isDesktopAudio(new Uint8Array(event.data))){
          const raw=new Uint8Array(event.data);
          if(platformBackend.value==="linux-x11" || directAudioAllowed.value){
            playDirectAudioChunk(raw);
          } else {
            receiver?.audioChunk(raw);
          }
          return;
        }
        if(isDesktopCursor(new Uint8Array(event.data))){if(separateCursor.value&&!secureDesktop.value)cursorRenderer?.accept(decodeDesktopCursor(new Uint8Array(event.data)));return;}
        if (isDesktopMediaChunk(new Uint8Array(event.data))) {
          receiver?.chunk(new Uint8Array(event.data));
          return;
        }
        if (!ready.value || decoding) throw new Error("画像の順序が不正です");
        decoding = true;
        const frame = decodeDesktopFrame(new Uint8Array(event.data)),
          start = performance.now();
        if(frame.info.format !== "image/jpeg" || frame.info.update)throw new Error("未対応の画像形式です");
        if (frame.info.seq <= lastDrawn) throw new Error("画像の順序が不正です");
        const el = canvas.value;
        if (!el) throw new Error("描画先がありません");
        if (
          !(await renderDesktopUpdate(sourceCanvas, frame, chain, () => !dead && version === epoch && lease.current()))
        )
          return;
        if(!lease.current() || version !== epoch) return;
        if (!receiver?.active) {
          if (el.width !== sourceCanvas.width || el.height !== sourceCanvas.height) {
            el.width = sourceCanvas.width;
            el.height = sourceCanvas.height;
          }
          el.getContext("2d")!.drawImage(sourceCanvas, 0, 0);
        }
        info.value = frame.info;
        platformIdle.value=false;
        lastDrawn = frame.info.seq;
        startupRetries = 0;
        rendered.value++;
        cursorRenderer?.paint();
        drawMs.value = performance.now() - start;
        decoding = false;
        send({ type: "ack", seq: frame.info.seq });
      } else {
        const m = JSON.parse(String(event.data));
        if(!m || !["ready","control","input_ack","error","clipboard_state","clipboard_result","audio_status"].includes(m.type))throw Error("未対応のデスクトップ応答です");
        const keys=Object.keys(m);
        if(m.type==="ready" && (keys.some(key=>!["type","title","width","height","backend","allowInput","inputCapabilities","extendedInput","allowClipboard","allowAudio","monitorLayout"].includes(key)) || (m.backend!=="linux-portal" && m.backend!=="linux-x11" && m.backend!=="windows-gdi") || typeof m.allowClipboard!=="boolean" || ("allowAudio" in m && typeof m.allowAudio!=="boolean")))throw Error("未対応のデスクトップ機能です");
        if(m.type==="audio_status" && (keys.length!==2 || !["starting","running","unavailable","stopped"].includes(m.state)))throw Error("音声状態が不正です");
        if(m.type==="clipboard_state" && (keys.length!==2 || typeof m.enabled!=="boolean"))throw Error("クリップボード状態が不正です");
        if(m.type==="clipboard_result" && (keys.some(key=>!["type","id","ok","text"].includes(key)) || !Number.isSafeInteger(m.id) || m.id<=0 || typeof m.ok!=="boolean" || ("text" in m && (typeof m.text!=="string" || !m.ok || m.text.length>DESKTOP_CLIPBOARD_LIMIT))))throw Error("クリップボード応答が不正です");
        if(m.type==="control" && (keys.length!==2 || typeof m.enabled!=="boolean"))throw Error("操作状態が不正です");
        if(m.type==="input_ack" && (keys.length!==2 || !Number.isSafeInteger(m.seq) || m.seq<=0))throw Error("入力応答が不正です");
        if(m.type==="error" && (keys.length!==2 || typeof m.message!=="string" || m.message.length>1024))throw Error("エラー応答が不正です");
        if(m.type==="signin_required"){
          if(!endpointEncrypted.value||signinOffer.value||signinSession.value||ready.value)throw Error("サインイン接続の状態が不正です");
          signinOffer.value=DesktopSigninRequired.parse(m);status.value="サインイン画面への接続許可を待っています";return;
        }
        if(m.type==="agent_endpoint_available"){
          if(!endpointEncrypted.value)throw Error("暗号化エージェントの接続状態が不正です");
          const message=DesktopEndpointAgentPeers.parse(m);endpointAgentAvailable.value=true;endpointAgentPeers.value=message.peers;
          if(!message.peers.some(peer=>peer.fingerprint===endpointAgentSelected.value))endpointAgentSelected.value=message.peers[0]?.fingerprint??"";endpointAgentBusy.value=false;return;
        }
        if(m.type==="agent_endpoint_ticket"){
          if(!endpointEncrypted.value||!endpointAgentAvailable.value)throw Error("暗号化エージェントの接続状態が不正です");
          const message=DesktopEndpointAgentTicket.parse(m),grant=parseDesktopAgentGrant(message.code);
          if(grant.recipient!==endpointAgentSelected.value||grant.machineId!==props.machineId||grant.origin!==location.origin){revokeAgentAccess();endpointAgentNotice.value="候補が変わったため許可を取り消しました。";return;}
          agentTicket.value=message.code;agentExpires.value=message.expiresAt;endpointAgentBusy.value=false;return;
        }
        if(m.type==="agent_endpoint_error"){
          if(!endpointEncrypted.value)throw Error("暗号化エージェントの接続状態が不正です");endpointAgentNotice.value=DesktopEndpointAgentError.parse(m).message;endpointAgentBusy.value=false;return;
        }
        if(m.type==="protected_files_available"){if(typeof m.enabled!=="boolean")throw Error("Invalid protected files capability");protectedFilesAvailable.value=m.enabled;return;}
        if(m.type==="protected_files_ready"){if(!ready.value||!protectedMode.value||!elevatedScreen.value||!protectedFilesAvailable.value)throw Error("Unexpected protected files proof");const proof=DesktopProtectedFilesReady.parse(m);filesCap.value=true;fileCheckpoints.value=proof.fileCheckpoints===true;durableFileCheckpoints.value=proof.durableFileCheckpoints===true;foldersCap.value=proof.folders===true;folderCheckpoints.value=proof.folderCheckpoints===true;durableFolderCheckpoints.value=proof.durableFolderCheckpoints===true;return;}
        if(m.type==="shared_virtual_available"){if(typeof m.enabled!=="boolean")throw Error("Invalid shared virtual capability");sharedVirtualAvailable.value=m.enabled;return;}
        if(m.type==="shared_protected_available"){
          if(typeof m.enabled!=="boolean")throw Error("Invalid protected sharing capability");
          sharedProtectedAvailable.value=m.enabled;return;
        }
        if(m.type==="independent_monitors_available"){if(typeof m.enabled!=="boolean")throw Error("Invalid independent monitor capability");independentAvailable.value=m.enabled;}
        if(m.type==="shared_monitors_available"){if(typeof m.enabled!=="boolean")throw Error("Invalid shared monitors capability");sharedMonitorsAvailable.value=m.enabled;if(!m.enabled)sharedMonitorsScreen.value=false;}
        else if(m.type==="shared_deltas_available"){if(typeof m.enabled!=="boolean")throw Error("Invalid shared deltas capability");sharedDeltasAvailable.value=m.enabled;if(!m.enabled)sharedDeltasScreen.value=false;}
        else if(m.type==="clipboard_busy"){clipboardNotice.value="他の窓がクリップボードを共有中です。その窓で解除してから許可してください。";}
        else if(m.type==="shared_clipboard_available"){if(typeof m.enabled!=="boolean")throw Error("Invalid shared clipboard capability");sharedClipboardAvailable.value=m.enabled;if(!m.enabled)sharedClipboardScreen.value=false;}
        else if(m.type==="shared_cursor_available"){if(typeof m.enabled!=="boolean")throw Error("Invalid shared cursor capability");sharedCursorAvailable.value=m.enabled;if(!m.enabled)sharedCursorScreen.value=false;}
        else if(m.type==="monitor_topology_changed"){monitorChanged=true;freshControlRequired.value=true;sharedMonitorDevice.value=undefined;maximumDisplay.value=false;requestedDisplay=undefined;monitorDevice.value=undefined;ready.value=false;control.value=false;error.value="接続先のモニター構成が変更されました。接続し直してください。";stop();status.value="停止";}
        else if(m.type==="microphone_ticket"){
          if(microphoneSocket||typeof m.ticket!=="string"||!/^[A-Za-z0-9_-]{43}$/.test(m.ticket))throw Error("Invalid microphone attachment");
          const pipe=microphoneSocket=desktopSockets.open(url,DESKTOP_MICROPHONE_PROTOCOL);
          const client=microphoneClient=new DesktopMicrophoneClient(value=>{if(pipe.readyState!==WebSocket.OPEN||pipe.bufferedAmount>8192)return false;pipe.send(JSON.stringify(value));return true;},state=>microphoneState.value=state,{protectedActor:m.protectedMicrophone===true&&elevatedScreen.value,opus:m.codec==="opus",codec:codec=>microphoneCodec.value=codec==="opus"?"Opus 32 kbps":"PCM"});
          pipe.onopen=()=>{if(version===epoch)pipe.send(JSON.stringify({type:"video_viewer",ticket:m.ticket}));};
          pipe.onmessage=event=>{if(version!==epoch||microphoneSocket!==pipe)return;try{if(typeof event.data!=="string"||event.data.length>1024)throw Error("Invalid microphone result");client.receive(JSON.parse(event.data));}catch{client.stop();pipe.close();}};
          pipe.onerror=()=>pipe.close();pipe.onclose=()=>{if(version===epoch&&microphoneSocket===pipe)resetMicrophone();};
        }else if(m.type==="microphone_ready"){microphonePipeReady.value=true;}
        else if(m.type==="microphone_closed"){resetMicrophone();error.value="マイク転送の接続が切れました。デスクトップを接続し直してください。";}
        else if(m.type==="files_ticket"){
          if(fileSocket||typeof m.ticket!=="string"||!/^[A-Za-z0-9_-]{43}$/.test(m.ticket))throw Error("Invalid file attachment");
          const pipe=fileSocket=desktopSockets.open(url,DESKTOP_FILES_PROTOCOL);const client=fileClient.value=new DesktopFileClient(value=>{if(pipe.readyState!==WebSocket.OPEN||pipe.bufferedAmount>262144)return false;pipe.send(JSON.stringify(value));return true;},()=>pipe.close());
          pipe.onopen=()=>{if(version===epoch)pipe.send(JSON.stringify({type:"video_viewer",ticket:m.ticket}));};
          pipe.onmessage=event=>{if(version!==epoch||fileSocket!==pipe)return;try{if(typeof event.data!=="string"||event.data.length>100000)throw Error("Invalid file result");client.receive(JSON.parse(event.data));}catch{client.stop();pipe.close();}};
          pipe.onerror=()=>pipe.close();pipe.onclose=()=>{if(version===epoch&&fileSocket===pipe)resetFiles();};
        }else if(m.type==="files_ready"){filesReady.value=true;}
        else if(m.type==="files_closed"){resetFiles();}
        else if(m.type==="clipboard_rich_ticket"){
          if(richSocket||typeof m.ticket!=="string"||!/^[A-Za-z0-9_-]{43}$/.test(m.ticket))throw Error("Invalid clipboard attachment");
          const pipe=richSocket=desktopSockets.open(url,DESKTOP_RICH_CLIPBOARD_PROTOCOL);
          const client=richClient=new DesktopRichClipboardClient(value=>{if(pipe.readyState!==WebSocket.OPEN||pipe.bufferedAmount>65536)return false;pipe.send(JSON.stringify(value));return true;},()=>!dead&&version===epoch&&clipboardGranted.value&&richClipboard.value&&richPipeReady.value);
          pipe.onopen=()=>{if(version===epoch)pipe.send(JSON.stringify({type:"video_viewer",ticket:m.ticket}));};
          pipe.onmessage=event=>{if(version!==epoch||richSocket!==pipe)return;try{if(typeof event.data!=="string"||event.data.length>32768)throw Error("Invalid clipboard result");client.receive(JSON.parse(event.data));}catch{client.stop();pipe.close();}};
          pipe.onerror=()=>pipe.close();pipe.onclose=()=>{if(version!==epoch||richSocket!==pipe)return;resetRichClipboard();clipboardNotice.value="画像・書式の接続が終了しました。テキスト共有は継続できます";};
        }else if(m.type==="clipboard_rich_ready"){richPipeReady.value=true;}
        else if(m.type==="clipboard_rich_closed"){resetRichClipboard();clipboardNotice.value="画像・書式の接続が終了しました。テキスト共有は継続できます";}
        else if(m.type==="image_ticket"){

          if(imageSocket||typeof m.ticket!=="string"||!/^[A-Za-z0-9_-]{43}$/.test(m.ticket))throw Error("Invalid image attachment");
          const image=imageSocket=desktopSockets.open(url,DESKTOP_IMAGE_LANE_PROTOCOL);image.binaryType="arraybuffer";
          image.onopen=()=>{if(version===epoch)image.send(JSON.stringify({type:"video_viewer",ticket:m.ticket}));};
          image.onmessage=e=>{if(version===epoch&&imageSocket===image)void socket.onmessage?.call(socket,e);};
          image.onerror=()=>image.close();
        }else if(m.type==="image_closed"){imageSocket?.close();imageSocket=undefined;}
        else if (m.type === "video_ticket") {
          if (videoSocket || typeof m.ticket !== "string" || !/^[A-Za-z0-9_-]{43}$/.test(m.ticket)) throw Error("Invalid video attachment");
          videoExpected=true; videoReady=false; nativeVideo.value=false;
          const video = videoSocket = desktopSockets.open(url, DESKTOP_VIDEO_LANE_PROTOCOL);
          video.binaryType="arraybuffer";
          video.onopen=()=>{if(version===epoch)video.send(JSON.stringify({type:"video_viewer",ticket:m.ticket}));};
          video.onmessage=event=>{if(version===epoch&&videoSocket===video)void socket.onmessage?.call(socket,event);};
          video.onerror=()=>video.close();
          video.onclose=()=>{
            if(version!==epoch||videoSocket!==video)return;
            videoReady=false;nativeVideo.value=false;
            // A sends an id-bound images status for an active native stream.
          };
        } else if (m.type === "video_ready") {
          videoReady=true; nativeVideo.value=nativeSupported;
        } else if (m.type === "video_closed") {
          videoReady=false; nativeVideo.value=false;
        } else if (m.type === "ready") {
          const r = DesktopReady.parse(m);
          if(r.lockScreenCover===true){freshControlRequired.value=true;stop(true);status.value="停止";error.value="接続先の共有プログラムを更新してください。旧ロック画面方式には接続できません。";return;}
          virtualNativeDragReady.value=virtualNativeDragRequested.value&&virtualScreen.value&&r.virtualNativeDrag===true;
          if(signinOffer.value||signinSession.value&&(!r.secureDesktop||r.protectedDesktop||r.allowMedia||r.nativeVideo||r.allowClipboard||r.files||r.microphone))throw Error("サインイン画面の機能が不正です");
          secureDesktop.value = r.secureDesktop === true;
          if(signinSession.value&&activeSettings.value)activeSettings.value={...activeSettings.value,display:undefined,deltas:false,adaptive:false,image:{colorMode:"full",showCursor:false}};
          protectedMode.value=r.protectedDesktop;sharedProtectedAvailable.value=r.sharedProtectedAvailable===true;

          imeKeys.value = r.imeKeys === true;
          if(localMonitor.value&&(independentScreen.value?r.monitorLayout?.selected!==sharedMonitorDevice.value:!monitorViewport(r.monitorLayout,localMonitor.value))){
            error.value="選択したモニターを表示できません。共有方式とモニターIDを確認し、元の窓から開き直してください。";stop();return;
          }
          extendedInput.value = r.extendedInput === true;
          if (secureDesktop.value) text.value = "";
          title.value = signinSession.value ? "Windowsのサインイン画面" : protectedMode.value ? (protectedMode.value==="elevated-uac"?"WindowsのUAC確認画面":"Windowsの管理者画面") : secureDesktop.value ? "Windowsのロック解除" : r.title;
          allowed.value = r.allowInput;
          ready.value = connected.value = true;
          if(r.imageLane)send({type:"image_ready"});
          synthetic.value = r.backend === "synthetic";
          platformBackend.value=r.backend==="linux-portal"||r.backend==="linux-x11"||r.backend==="macos-sck"?r.backend:undefined;inputCapabilities.value=r.inputCapabilities;
          if(platformBackend.value&&activeSettings.value)activeSettings.value={...activeSettings.value,deltas:false,adaptive:false,image:{colorMode:"full",showCursor:activeSettings.value.image.showCursor}};
          protectedMicrophone.value=r.protectedMicrophone===true&&!!r.protectedDesktop;
          microphoneAvailable.value=r.microphone===true&&(!r.secureDesktop||protectedMicrophone.value);
          allowMedia.value = r.allowMedia === true;
          separateCursor.value=r.cursor===true&&!secureDesktop.value;
          if(separateCursor.value)cursorRenderer=new DesktopCursorRenderer(()=>canvas.value,()=>cursorCanvas.value,r.width,r.height,()=>control.value);
          nativeSupported=r.nativeVideo===true;
          nativeCodecs.value=r.nativeCodecs===true;nativeCodecCandidates.value=r.nativeCodecCandidates??[];nativeAdaptive.value=r.nativeAdaptive===true;nativeCadence.value=r.nativeCadence===true;nativeMaxFps.value=r.nativeMaxFps===60?60:30;nativeDatagrams.value=r.nativeDatagrams===true;nativeAudio.value=r.nativeAudio===true;richClipboard.value=r.richClipboard===true;
          nativeVideo.value=nativeSupported&&(!videoExpected||videoReady);
          mediaTransport.value=preferredTransport.value;
          if(nativeSupported&&!allowMedia.value)mediaTransport.value="native";
          else if(!nativeSupported&&mediaTransport.value==="native")mediaTransport.value="auto";
          virtualActive.value=r.virtualDisplay===true;virtualMonitors.value=r.virtualMonitors===true;monitorLayout.value=r.monitorLayout;if(r.secureDesktop)monitorDevice.value=undefined;else if(r.monitorLayout)monitorDevice.value=r.monitorLayout.selected;
          filesCap.value=r.files===true;fileCheckpoints.value=r.fileCheckpoints===true;durableFileCheckpoints.value=r.durableFileCheckpoints===true;durableFolderCheckpoints.value=r.durableFolderCheckpoints===true;foldersCap.value=r.folders===true;folderCheckpoints.value=r.folderCheckpoints===true;
          allowClipboard.value = r.allowClipboard === true;
          directAudioAllowed.value = (r as { allowAudio?: boolean }).allowAudio === true;
          directAudioActive.value = false;
          directAudioStatus.value = "stopped";
          directAudioChunks.value = 0;
          dynamicQuality.value = r.dynamicQuality === true;
          displayModes.value = r.display?.modes ?? [];
          if (!secureDesktop.value && maximumDisplay.value && !r.display) {
            maximumDisplay.value = false;
            error.value = "Bでディスプレイ解像度の変更が許可されていません";
          }
          if (!secureDesktop.value) scheduleDisplay();
          status.value = signinSession.value ? "サインイン画面・閲覧中" : protectedMode.value ? "管理者画面・閲覧中" : secureDesktop.value ? "ロック画面・閲覧中" : "閲覧中";
        } else if ((m.type === "session_unlocked" && secureDesktop.value) || (m.type === "session_locked" && !secureDesktop.value) || (m.type === "lock_screen_changed" && (secureDesktop.value || !ready.value))) {
          sourceChanged(m.type === "session_locked" || m.type === "lock_screen_changed" ? "ロック画面に閲覧で再接続中" : "解除しました。通常画面に閲覧で再接続中");
        } else if (m.type === "audio_status") {
          const st = typeof (m as { state?: unknown }).state === "string" ? (m as { state: string }).state : "stopped";
          directAudioStatus.value = st;
          if (st !== "running" && st !== "starting") {
            directAudioActive.value = false;
            stopDirectAudioPlayer();
          }
        } else if (m.type === "media_status") {
          const state = DesktopMediaStatus.parse(m);
          if(state.state==="images" && receiver && receiver.id!==state.id)return;
          mediaState.value = state.state;
          if(["native","rtc","relay"].includes(state.state))mediaStarted(state.id);
          if(state.state==="negotiating")nativeActualCodec.value=undefined;if(state.codecRequested)nativeRequestedCodec.value=state.codecRequested;if(state.codec)nativeActualCodec.value=state.codec;nativeCodecFallback.value=state.codecFallback??"";
          mediaAudio.value = state.audio||(state.nativeAudio===true&&nativeAudioState.value==="running");nativeUdpActive.value=state.datagrams===true;
          if (state.state === "images") {
            if(mediaTransport.value==="native"&&state.reason==="unavailable")error.value="GPU動画を利用できないため画像配信に戻しました";
            else if(mediaTransport.value==="native"&&state.reason==="congested")error.value="動画の描画待ちが続いたため画像配信に戻しました";
            receiver?.stop();
            receiver = undefined;nativeAudioState.value="";
            sound.value = false;
            restoreImage();releaseInputs();
          } else if (state.state === "negotiating" && receiver?.id !== state.id) {
            receiver?.stop();
            nativeStats.value=null;nativeAudioState.value="";mediaAudio.value=false;sound.value=false;
            videoStatsAt=videoStatsCount=0;videoFps.value=0;
            receiver = new DesktopMediaReceiver(
              state.id,
              send,
              (video, count, videoWidth, videoHeight) => {
                if (dead || version !== epoch || !canvas.value) return;
                if (
                  activeSettings.value?.display && !(mediaState.value==="native"&&nativeAdaptive.value) &&
                  (videoWidth !== activeSettings.value.display.width || videoHeight !== activeSettings.value.display.height)
                ) {
                  stopVideo();
                  error.value = "動画が等倍の画素数を維持できないため画像配信に戻しました";
                  return;
                }
                const el = canvas.value;
                el.width = videoWidth;
                el.height = videoHeight;
                el.getContext("2d")!.drawImage(video, 0, 0, el.width, el.height);
                videoFrames.value = count;
                cursorRenderer?.paint();
                const now=performance.now();
                if(!videoStatsAt){videoStatsAt=now;videoStatsCount=count;}
                else if(now-videoStatsAt>=1000){videoFps.value=(count-videoStatsCount)*1000/(now-videoStatsAt);videoStatsAt=now;videoStatsCount=count;}
              },
              (value) => {
                mediaState.value = value;
                if(["native","rtc","relay"].includes(value)&&!dead&&version===epoch&&receiver?.id===state.id)mediaStarted(state.id);
                if (value === "images") {
                  if(mediaTransport.value==="native")error.value="GPU動画を利用できないため画像配信に戻しました";
                  restoreImage();
                  releaseInputs();
                }
              },
              state.iceServers as RTCIceServer[] | undefined,state.datagrams===true,state.nativeAudio===true,
              value=>{if(dead||version!==epoch||receiver?.id!==state.id)return;if(!(value==="stopped"&&nativeAudioState.value==="unavailable"))nativeAudioState.value=value;mediaAudio.value=value==="running";if(!mediaAudio.value){soundRequestSeq++;sound.value=false;}},state.nativeCodecs===true,
            );
          }
        } else if (m.type === "rtc_signal") {
          const signal = DesktopMediaSignal.parse(m);
          if (receiver?.id === signal.id)
            await receiver.signal(signal.signal as Parameters<DesktopMediaReceiver["signal"]>[0]);
        } else if (m.type === "media_stream") {
          const stream = DesktopMediaStream.parse(m);
          if (receiver?.id === stream.id) {if(isDesktopNativeStream(stream))receiver.nativeStream(stream.generation,stream.codec,stream.width,stream.height,stream.window,stream.datagrams===true,stream.baseSeq);else receiver.stream(stream.generation, stream.mime);}
        } else if(m.type==="native_profile_pending"){const pending=DesktopNativeProfilePending.parse(m);if(receiver?.id===pending.id)receiver.profilePending(pending);
        } else if(m.type==="native_audio_status"){const audio=DesktopNativeAudioStatus.parse(m);if(receiver?.id===audio.id)receiver.audioStatus(audio);
        } else if(m.type==="native_frame_notice"){const notice=DesktopNativeFrameNotice.parse(m);if(receiver?.id===notice.id)receiver.notice(notice);
        } else if(m.type==="native_video_stats") {
          const stats=DesktopNativeVideoStats.parse(m);if(receiver?.id===stats.id)nativeStats.value=stats;
        } else if (m.type === "media_unavailable")
          mediaNotice.value = "接続先のメディア補助画面と共有許可を確認してください";
        else if (m.type === "clipboard_state") {
          const grant=clipGrants.shift();
          if(!grant)throw Error("クリップボード状態が不正です");
          if(grant.intent===clipIntent && grant.enabled===clipWanted.value) {
            clipboardGranted.value = grant.enabled && m.enabled === true;
            if (!clipboardGranted.value) clearClipboard();
          }
        } else if (m.type === "clipboard_result") {
          const result = DesktopClipboardResult.parse(m),
            wait = clipWaits.get(result.id);
          if (wait) {
            // Keep the waiter owned until validation succeeds: stop() will
            // reject it if malformed input closes this socket.
            if(result.ok && ((wait.operation==="read" && typeof result.text!=="string") || (wait.operation==="write" && result.text!==undefined)))throw Error("クリップボード応答が不正です");
            clipWaits.delete(result.id);
            clearTimeout(wait.timer);
            if (result.ok) wait.resolve(result.text);
            else wait.reject(new Error("共有元のクリップボード操作が拒否されました"));
          }
        } else if (m.type === "agent_ticket") {
          if (!endpointEncrypted.value&&typeof m.ticket === "string" && /^[A-Za-z0-9_-]{43}$/.test(m.ticket))
            agentTicket.value = m.ticket;
        } else if (m.type === "agent_state") {
          inputSender.clear();
          agentActive.value = m.active === true;
          agentExpires.value = typeof m.expiresAt === "number" ? m.expiresAt : 0;
          if (agentActive.value || !agentExpires.value){agentTicket.value = "";endpointAgentBusy.value=false;}
          control.value = false;
          cursorRenderer?.clearPrediction();
          status.value = agentActive.value ? "エージェント操作中" : "閲覧中";
        } else if (m.type === "control") {
          const requestedControl=controlPending||control.value||(!freshControlRequired.value&&!controlCancelled);
          if(m.enabled!==true&&(controlPending||control.value))controlCancelled=true;
          controlPending=false;
          inputSender.clear();
          escapePress.reset(); mouseButtons.reset(); modifiers.reset();
          control.value = m.enabled === true && allowed.value&&requestedControl;
          if(m.enabled===true&&!requestedControl)send({type:"control",enabled:false});
          if(control.value){endpointAgentBusy.value=false;agentActive.value=false;agentExpires.value=0;agentTicket.value="";}
          if(!control.value)cursorRenderer?.clearPrediction();
          status.value = agentActive.value
            ? "エージェント操作中"
            : control.value
              ? "操作中"
              : "閲覧中";
          if (control.value) canvas.value?.focus();

        } else if (
          m.type === "stats" &&
          [m.fps, m.mbps, m.ackP95Ms].every((v) => typeof v === "number" && Number.isFinite(v))
        ) {
          stats.value = m;
          if (adaptive.value && dynamicQuality.value) {
            const policy = qualityController?.sample(
              m.ackP95Ms,
              drawMs.value,
              socket.bufferedAmount,
            );
            if (policy) send(policy);
          }
        } else if(m.type==="platform_idle"){
          const notice=sourceIdle.receive(m,{backend:platformBackend.value,ready:ready.value,pending:decoding?1:0,seq:lastDrawn});if(notice){platformIdle.value=true;platformIdleCounter.value=notice.counter;}
        } else if (m.type === "input_ack") {
          nativeTransfer.value?.ack(m.seq);
          const at = inputs.get(m.seq);
          if (at !== undefined) {
            inputAckMs.value = performance.now() - at;
            inputs.delete(m.seq);
          }
        } else if(m.type==="protected_desktop_failure"){
          const failure=DesktopProtectedFailure.safeParse(m);
          if(failure.success&&failure.data.code==="source_changed"&&elevatedScreen.value){sourceChanged("管理者画面の切替を待って閲覧で再接続中");}
          else{const message=failure.success?desktopProtectedFailureMessage(failure.data.code):"管理者画面の状態を確認できません。閲覧で接続し直してください。";freshControlRequired.value=true;stop(true);status.value="停止";error.value=message;}
        } else if (m.type === "error") {
          if(elevatedScreen.value&&Object.keys(m).length===2&&m.message===desktopProtectedFailureMessage("source_changed")){sourceChanged("管理者画面の切替を待って閲覧で再接続中");return;}
          const message=typeof m.message === "string" ? m.message : "共有を開始できません";freshControlRequired.value=true;stop(true);status.value="停止";error.value=message;
        }
      }
    } catch (e) {
      if(dead||version!==epoch)return;
      error.value = e instanceof Error ? e.message : "表示に失敗しました";
      freshControlRequired.value=true;stop();
      status.value = "停止";
    }
  };
  socket.onclose = (event) => {
    if (version !== epoch) return;
    endpointEncrypted.value=desktopSockets.encrypted;
    if(endpointEncrypted.value&&event.reason&&!error.value)error.value=event.reason;
    const wasReady = ready.value;
    freshControlRequired.value=true;stop(true);
    status.value = "終了";
    if(monitorChanged){status.value="停止";return;}
    if(!wasReady&&switchingFromVirtual){status.value="停止";error.value=(error.value?error.value+" ":"")+"指定した物理モニターへ切り替えられません。他の共有窓を閉じ、接続先のモニター構成と許可を確認してから接続し直してください。";return;}
    if(elevatedScreen.value){status.value="停止";if(!error.value)error.value=wasReady?"管理者画面の共有が終了しました。接続し直し、操作を許可し直してください。":"管理者画面を開始できません。接続先の許可と、必要な補助プログラムの準備・権限を確認してください。";return;}
    if(virtualScreen.value&&!wasReady){status.value="停止";error.value=(error.value?error.value+" ":"")+"仮想画面を作成できません。接続先の許可設定とOSの対応を確認してください。Windowsでは署名済みドライバーと、必要な権限の補助プログラムの準備も必要です。";return;}
    if (!wasReady && activeSettings.value?.display) {
      maximumDisplay.value = false;
      requestedDisplay = undefined;
      error.value =
        "Bの解像度を変更できませんでした。共有元で対応モードと復元状態を確認してください。";
    }
    if (!wasReady && !error.value)
      error.value = "共有元が終了しました。Bの補助プログラム設定を確認してください。";
  };
  socket.onerror = () => {
    endpointEncrypted.value=desktopSockets.encrypted;
    if (version === epoch) error.value = endpointEncrypted.value?"暗号化接続を確立できません。指紋と接続先の許可を確認してください。":"共有用の接続を確立できませんでした";
  };
}
function restoreImage() {
  const el = canvas.value;
  if (!el || !sourceCanvas.width || !sourceCanvas.height) return;
  el.width = sourceCanvas.width;
  el.height = sourceCanvas.height;
  el.getContext("2d")!.drawImage(sourceCanvas, 0, 0);
  cursorRenderer?.paint();
}
function input(value: unknown) {
  const parsed = RemoteDesktopInput.safeParse(value);
  if (!parsed.success || !canInput()) return;
  if(!(parsed.data.kind==="pointer"&&parsed.data.event==="down"&&parsed.data.button===0))nativeTransfer.value?.interrupt();
  inputSender.submit(parsed.data);
}
function canInput() {
  return control.value && ready.value && lastDrawn > 0;
}
function sendInput(value: RemoteDesktopInput) {
  if(!supportsDesktopInput(inputCapabilities.value,value)){error.value="この接続先OSでは、このキー・入力操作に対応していません。";return;}
  // A scheduled move must still belong to the current share and permission.
  if (!canInput()) return;
  const id = ++seq;
  inputs.set(id, performance.now());
  if (inputs.size > 64) inputs.delete(inputs.keys().next().value!);
  send({ type: "input", seq: id, input: value });
  if(value.kind==="pointer"&&value.event==="down"&&value.button===0)nativeTransfer.value?.sent(id);
}
function pointer(e: PointerEvent, event: "move" | "down" | "up") {
  escapePress.reset();
  if (!control.value || !canvas.value || !info.value) return;
  const r = canvas.value.getBoundingClientRect();
  if (!r.width || !r.height) return;
  const x = (e.clientX - r.left) / r.width, y = (e.clientY - r.top) / r.height;
  if ((event === "down" || (event === "move" && e.buttons === 0)) && (x < 0 || x > 1 || y < 0 || y > 1)) return;
  if (event === "down") { canvas.value.focus(); canvas.value.setPointerCapture(e.pointerId); }
  const position = crop.value&&monitorLayout.value?monitorPointer(monitorLayout.value,localMonitor.value,x,y)!:{ x: Math.max(0, Math.min(1,x)), y: Math.max(0, Math.min(1,y)) };
  const onMonitor=!monitorLayout.value||!!desktopMonitorAt(monitorLayout.value,position.x,position.y);
  if(onMonitor)cursorRenderer?.local(position.x,position.y);
  const nativePoint={...position,clientX:e.clientX,clientY:e.clientY};
  if(nativeTransfer.value?.pointer(nativePoint,event,e.buttons))return;
  if(event==="down"&&onMonitor&&e.button===0&&e.buttons===1&&e.pointerType==="mouse"&&e.isTrusted&&!e.ctrlKey&&!e.altKey&&!e.shiftKey&&!e.metaKey&&nativeTransfer.value?.begin(nativePoint))nativePointerId=e.pointerId;

  for (const change of mouseButtons.update(e.buttons)) {
    if(!onMonitor&&change.event==="down")continue;
    if (change.button > 2 && !extendedInput.value) {
      error.value = "接続先を更新すると、マウスの戻る・進むを利用できます";
      continue;
    }
    input({kind:"pointer",...position,...change});
  }
  if (event === "move"&&onMonitor) input({kind:"pointer",...position,event:"move",button:0});
  if (event === "up" && canvas.value.hasPointerCapture(e.pointerId)) canvas.value.releasePointerCapture(e.pointerId);
  if(event==="up")nativePointerId=undefined;
}
function nativeFallback(point:{x:number;y:number}|undefined){if(point&&(!monitorLayout.value||desktopMonitorAt(monitorLayout.value,point.x,point.y)))input({kind:"pointer",x:point.x,y:point.y,event:"move",button:0});}
function nativeHandoff(){const el=canvas.value,id=nativePointerId;nativePointerId=undefined;if(el&&id!==undefined&&el.hasPointerCapture(id))el.releasePointerCapture(id);relinquish();}
function submitText() {
  input({kind:"text",text:text.value});
  // Clearing the draft disables the focused submit button; keep focus in the viewer.
  canvas.value?.focus({preventScroll:true});
  text.value = "";
}
function wheel(e: WheelEvent) {
  if(monitorLayout.value&&canvas.value){const rect=canvas.value.getBoundingClientRect();if(!rect.width||!rect.height||!desktopMonitorAt(monitorLayout.value,(e.clientX-rect.left)/rect.width,(e.clientY-rect.top)/rect.height))return;}
  escapePress.reset(); input({kind:"wheel",delta:Math.max(-1200,Math.min(1200,Math.round(-e.deltaY)))});
}
async function windowFocusOut(e: FocusEvent) {
  escapePress.reset();
  if (e.target === canvas.value) return; // Canvas has its own blur handler.
  mouseButtons.reset(); modifiers.reset();
  releaseInputs();
  // During blur, activeElement may temporarily be body before relatedTarget gains focus.
  if (e.relatedTarget instanceof Node) {
    if (!windowElement.value?.contains(e.relatedTarget)) relinquish();
    return;
  }
  // Maximizing can move the focused toolbar DOM before restoring canvas focus.
  await nextTick();
  if (!windowElement.value?.contains(document.activeElement)) relinquish();
}
function canvasBlur(e: FocusEvent) {
  escapePress.reset(); mouseButtons.reset(); modifiers.reset();
  if (e.relatedTarget instanceof Element && e.relatedTarget.closest("[data-remote-desktop]")) releaseInputs();
  else relinquish();
}
async function leaveDesktop() {
  relinquish();
  if (agentExpires.value || endpointAgentBusy.value) revokeAgentAccess();
  if (maximized.value) await toggleMaximize();
  await nextTick();
  const active = document.activeElement;
  if (active instanceof HTMLElement && windowElement.value?.contains(active)) active.blur();
}
function toggleControl() {
  if(!control.value&&freshControlRequired.value&&(!ready.value||!allowed.value||lastDrawn<=0))return;
  startupRetries = 0;
  send({ type: "control", enabled: !control.value });
}
function sendIme(code: ImeKeyCode) {
  if (!imeKeys.value || !control.value || !ready.value) return;
  // Dedicated IME keys can have no physical keyup. Pair immediately so a later
  // press is never lost and focus changes cannot leave a remote key held down.
  input({ kind: "key", code, down: true });
  input({ kind: "key", code, down: false });
}
function desktopKey(e: KeyboardEvent, down: boolean) {
  if (!windowElement.value?.contains(document.activeElement)) return;
  if (e.target instanceof Element && e.target.closest("input,textarea,select,[contenteditable]:not([contenteditable='false'])")) {
    escapePress.reset(); return;
  }
  const code = e.code || e.key;
  const modified = e.altKey || e.ctrlKey || e.metaKey || e.shiftKey;
  const leave = escapePress.key(code,down,e.repeat,modified,performance.now());
  if (code === "Escape" && !modified) {
    e.preventDefault(); e.stopPropagation();
    if (leave) { void leaveDesktop(); return; }
  }
  if (!control.value || !ready.value) return;
  // Every received key belongs to the remote surface, including Tab, modifiers,
  // shortcuts and composition-time physical keys; local form fields are above.
  e.preventDefault(); e.stopPropagation();
  for (const change of modifiers.update(e,down)) input(change);
  const ime = imeKeyCode(e);
  if (ime) { escapePress.reset(); if (down && !e.repeat) sendIme(ime); return; }
  const normalized = e.key === "ZenkakuHankaku" ? "ZenkakuHankaku" : code;
  const value = {kind:"key" as const,code:normalized,down};
  const parsed = RemoteDesktopInput.safeParse(value);
  if (!parsed.success) return;
  if (isExtendedDesktopInput(parsed.data) && !extendedInput.value) {
    error.value = "接続先を更新すると、この追加キーを利用できます"; return;
  }
  input(parsed.data);
}
function grip(e: PointerEvent) {
  if (props.embedded || maximized.value || (e.target as HTMLElement).closest("button")) return;
  drag = { x: e.clientX, y: e.clientY, left: position.value.x, top: position.value.y };
  (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
}
function move(e: PointerEvent) {
  if (drag)
    position.value = {
      x: Math.max(0, Math.min(innerWidth - 160, drag.left + e.clientX - drag.x)),
      y: Math.max(0, Math.min(innerHeight - 48, drag.top + e.clientY - drag.y)),
    };
}
function visibility() {
  if (document.hidden) relinquish();
}
watch(()=>desktopPort?.stamp.value,()=>{
  if(desktopLease && !desktopLease.current()){freshControlRequired.value=true;stop();status.value="停止";error.value="接続先が変わりました。閲覧で接続し直してください。";}
  else if(!desktopLease && !dead && !ready.value && status.value==="停止" && error.value==="この接続先ではデスクトップ共有を利用できません。" && desktopPort?.available(props.machineId)){connect(true);}
});
onMounted(() => {
  if (screenElement.value && typeof ResizeObserver !== "undefined") {
    displayObserver = new ResizeObserver(() => {
      if (screenElement.value) screenSize.value = { width: screenElement.value.clientWidth, height: screenElement.value.clientHeight };
      cursorRenderer?.paint();
    });
    displayObserver.observe(screenElement.value);
  }
  connect();
  window.addEventListener("blur", relinquish);
  document.addEventListener("visibilitychange", visibility);
});
onBeforeUnmount(() => {
  clearTimeout(displayTimer);
  displayObserver?.disconnect();
  clearInterval(clipboardTimer);
  dead = true;
  stop();
  desktopSockets.dispose();
  window.removeEventListener("blur", relinquish);
  document.removeEventListener("visibilitychange", visibility);
});
</script>

<template>
  <Teleport to="body" :disabled="embedded && !maximized">
    <section
      ref="windowElement"
      class="desktop-window"
      :class="{ maximized, 'soda-viewport-maximized': maximized, embedded: embedded && !maximized }"
      :style="embedded && !maximized ? undefined : windowStyle"
      role="dialog"
      aria-label="リモートデスクトップ"
      @dragover.prevent
      @drop.prevent.stop="dropFiles"
      data-remote-desktop
      tabindex="-1"
      @keydown.capture="desktopKey($event, true)"
      @keyup.capture="desktopKey($event, false)"
      @focusout="windowFocusOut"
      @keydown.stop
      @keyup.stop
    >
      <header
        :class="{ 'toolbar-collapsed': toolbarCollapsed }"
        @dblclick="maximizeFromTitle"
        @pointerdown="grip"
        @pointermove="move"
        @pointerup="drag = undefined"
        @pointercancel="drag = undefined"
      >
        <div v-show="!toolbarCollapsed" class="viewer-toolbar-content">
        <strong>{{ label }} — デスクトップ</strong><span data-desktop-status>{{ status }}</span>
        <span v-if="platformIdle" data-native-idle :data-idle-counter="platformIdleCounter">新しい画像待ち（最終画像を表示）</span>
        <button data-assistant-action
          :disabled="!ready || !allowed || (!control && freshControlRequired && rendered===0)"
          @pointerdown.prevent
          @click="toggleControl"
        >
          {{ agentActive ? "操作を引き取る" : control ? "閲覧に戻る" : "操作する" }}
        </button>
        <button data-assistant-action :disabled="!ready || !control || !imeKeys"
          :title="imeKeys ? '接続先のIMEをONにする' : '接続先をIMEキー対応版に更新してください'"
          @pointerdown.prevent @click="sendIme('ImeOn')">IME ON</button>
        <button data-assistant-action :disabled="!ready || !control || !imeKeys"
          :title="imeKeys ? '接続先のIMEをOFFにする' : '接続先をIMEキー対応版に更新してください'"
          @pointerdown.prevent @click="sendIme('ImeOff')">IME OFF</button>
        <button data-assistant-action
          v-if="directAudioAllowed"
          data-desktop-audio-toggle
          :data-audio-status="directAudioStatus"
          :data-audio-chunks="directAudioChunks"
          :aria-pressed="directAudioActive"
          :disabled="!ready"
          @pointerdown.prevent
          @click="toggleDirectAudio"
        >
          {{ directAudioActive ? "音声を停止" : "音声を聞く" }}
        </button>
        <button data-assistant-feature :aria-expanded="infoOpen" @click="infoOpen = !infoOpen">情報・設定</button>
        <button data-assistant-action data-desktop-maximize :aria-pressed="maximized" @click="toggleMaximize">
          {{ maximized ? "元に戻す" : "最大化" }}
        </button>
        <button data-assistant-action @click="close">閉じる</button>
        </div>
        <button data-assistant-feature type="button" class="viewer-collapse-button" :aria-expanded="!toolbarCollapsed"
          :aria-label="toolbarCollapsed ? '操作バーを表示' : '操作バーを畳む'"
          :title="toolbarCollapsed ? '操作バーを表示' : '操作バーを畳む'"
          @dblclick.stop @click="toggleToolbar">{{ toolbarCollapsed ? '▾' : '▴' }}</button>
      </header>
      <div v-if="!infoOpen&&(error||mediaNotice||!ready)" class="desktop-alert">
      <p v-if="error" role="alert">{{ error }}</p>
      <p v-if="mediaNotice" role="alert" data-media-notice>{{ mediaNotice }}</p>
      <div v-if="!ready" data-desktop-reconnect>
        <button data-assistant-action @click="reconnectViewing">閲覧で接続し直す</button>
        <button data-assistant-action v-if="elevatedScreen" @click="reconnectNormalViewing">通常画面へ戻って閲覧</button>
        <button data-assistant-action v-else-if="sharedProtectedAvailable" @click="reconnectProtectedViewing">管理者画面へ切り替えて閲覧</button>
        <button data-assistant-action v-if="error&&!elevatedScreen" @click="resetMonitor">既定のモニターで接続し直す</button>
      </div>
      </div>
      <div v-if="signinOffer" data-desktop-signin-consent role="group" aria-label="サインイン画面への接続許可">
        <p>Windowsのサインイン画面に接続します。今回の接続だけ許可し、最長120秒で終了します。ログインや画面構成の変更後は接続し直してください。</p>
        <button data-assistant-action @click="grantSignin(false)">閲覧だけ許可</button>
        <button data-assistant-action v-if="signinOffer.allowInput" @click="grantSignin(true)">キーボード・マウス操作も許可</button>
        <button data-assistant-action @click="close">キャンセル</button>
      </div>
      <div v-show="infoOpen" class="desktop-controls">
        <p v-if="error" role="alert">{{ error }}</p>
        <p v-if="mediaNotice" role="alert" data-media-notice>{{ mediaNotice }}</p>
        <div v-if="!ready" data-desktop-reconnect>
          <button data-assistant-action @click="reconnectViewing">閲覧で接続し直す</button>
          <button data-assistant-action v-if="elevatedScreen" @click="reconnectNormalViewing">通常画面へ戻って閲覧</button>
          <button data-assistant-action v-else-if="sharedProtectedAvailable" @click="reconnectProtectedViewing">管理者画面へ切り替えて閲覧</button>
          <button data-assistant-action v-if="error&&!elevatedScreen" @click="resetMonitor">既定のモニターで接続し直す</button>
        </div>
        <p v-if="ready&&endpointEncrypted" data-endpoint-encrypted>暗号化接続（相手の指紋を確認済み）</p>
        <DesktopEndpointPairing v-if="nativeCapabilities.endpoint" :machine-id="props.machineId" @reconnect="connect()" @plain="usePlainDesktop()" />
      <p v-if="title" class="target">
        {{ title }} <b v-if="synthetic">模擬画面（実デスクトップではありません）</b>
      </p>
      <p v-if="secureDesktop && !protectedMode" data-desktop-locked>
        <template v-if="signinSession">Windows標準の認証画面を表示しています。終了すると操作許可も破棄します。</template>
        <template v-else>Windows標準の認証画面で解除してください。認証情報は保存しません。解除後は閲覧専用に戻ります。</template>
        <button data-assistant-action v-if="!signinSession" :disabled="!control" @click="send({ type: 'sas' })">Ctrl+Alt+Del</button>
      </p>
      <p v-if="activeSettings && ready" data-desktop-applied>
        画像設定: <template v-if="activeSettings.display">{{activeSettings.display.width}}×{{activeSettings.display.height}}等倍（幅上限より優先）</template><template v-else>幅上限{{ activeSettings.width }}</template> / {{ activeSettings.fps }}fps上限 / JPEG
        {{ activeSettings.quality }} /
        {{
          { full: "フルカラー", rgb565: "約6.5万色", rgb332: "256色", gray16: "16階調グレー" }[
            activeSettings.image.colorMode
          ]
        }}
      </p>
      <p v-if="platformBackend" data-native-platform>{{platformBackend==='linux-portal'?'Linux / Portal':platformBackend==='linux-x11'?'Linux / X11':'macOS / ScreenCaptureKit'}}: {{virtualActive?"OSの許可した仮想画面":"OSの許可した通常画面"}}を共有しています。色はフルカラー、差分と自動画質調整は無効です。<template v-if="platformBackend==='linux-portal'||platformBackend==='linux-x11'">実験版です。静止中は最後の画像を表示し、人の操作を継続できます。エージェント操作には2秒以内に取得した実画像が必要です。</template></p>
      <template v-if="!signinSession">
      <label data-shared-desktop-option><input v-model="sharedScreen" :disabled="!nativeCapabilities.shared || props.monitorWindow?.independent" title="この接続では複数窓の共有に対応していません" type="checkbox" @change="changeSharedScreen" />複数viewerで同じ画面を共有</label>
      <label v-if="sharedScreen&&!elevatedScreen&&!virtualScreen&&sharedMonitorsAvailable" data-shared-monitors><input v-model="sharedMonitorsScreen" :disabled="props.monitorWindow?.independent" type="checkbox" @change="changeSharedMonitors" />モニター選択を共有（全ての窓で同じ選択が必要）</label>
      <label v-if="sharedScreen&&sharedMonitorsScreen&&!elevatedScreen&&!virtualScreen&&independentAvailable" data-independent-monitors><input v-model="independentScreen" :disabled="props.monitorWindow?.independent" type="checkbox" @change="changeIndependent" />モニターごとに独立して配信</label>
      <div v-if="sharedScreen&&sharedMonitorsScreen&&!elevatedScreen&&!virtualScreen&&!props.monitorWindow?.independent" data-shared-monitor-join><label>参加するモニターID<input v-model="sharedMonitorDevice" maxlength="128" placeholder="空欄は主画面" @keydown.enter.prevent="joinSharedMonitor" /></label><button data-assistant-action @click="joinSharedMonitor">このモニターで接続</button><small>{{independentScreen?"別のモニターIDでは独立した配信を開始します。同じIDでは同じ画質設定を選んでください。":"共有中の窓と同じモニターIDを指定してください。別のIDでは参加できません。"}}</small></div>
      <label v-if="sharedScreen&&!elevatedScreen&&sharedDeltasAvailable" data-shared-deltas><input v-model="sharedDeltasScreen" :disabled="!deltas" type="checkbox" @change="changeSharedDeltas" />差分画像を共有（全ての窓で同じ選択が必要）</label>
      <label v-if="sharedScreen&&!elevatedScreen&&sharedClipboardAvailable" data-shared-clipboard><input v-model="sharedClipboardScreen" type="checkbox" @change="changeSharedClipboard" />クリップボード経路を共有（全ての窓で同じ選択が必要）</label>
      <label v-if="sharedScreen&&!elevatedScreen&&sharedCursorAvailable" data-shared-cursor><input v-model="sharedCursorScreen" :disabled="!showCursor" type="checkbox" @change="changeSharedCursor" />独立カーソルを共有（全ての窓で同じ選択が必要）</label>
      <p v-if="sharedScreen" data-desktop-shared>{{ protectedMode ? "許可済みの管理者画面を画像で共有しています。" : nativeVideo ? "通常画面の画像・GPU動画を共有できます。動画の経路・codec・ビットレート・fpsは同じ設定を選んでください。" : "通常画面の画像配信です。" }}<template v-if="independentScreen">モニターごとに画質を選び、全体で最大8窓まで接続できます。</template><template v-else>同じ画質設定で最大8窓まで接続できます。</template>操作は1窓だけに許可され、他の窓からは引き継げません。操作中の窓で解除してから、別の窓で「操作する」を押してください。<template v-if="!protectedMode&&!platformBackend">対応する接続先ではシステム音声も共有でき、動画の解像度も各窓の希望を集約して調整します。固定設定の窓がある間は、その解像度を維持します。</template><template v-if="sharedClipboardScreen&&!elevatedScreen">クリップボードは別に1窓だけへ許可でき、操作権とは独立です。他の窓の許可は奪えません。</template><template v-else>クリップボードは利用できません。</template>OSの解像度変更は利用できません。<template v-if="!platformBackend">動画で遅れた窓は次のキーフレームから復帰します。</template><template v-else-if="platformBackend==='linux-portal'">静止中に新しい窓を開いた場合は、共有元から次の実画像が届くのを待ちます。</template></p>
      </template>
      <label v-if="!platformBackend&&!signinSession" data-protected-desktop-option><input v-model="elevatedScreen" :disabled="!nativeCapabilities.protected" title="この接続では利用できません" type="checkbox" @change="changeElevatedScreen" />管理者権限のアプリ・UAC画面を共有</label>
      <small v-if="!platformBackend&&!signinSession">画面の種類を選ぶと再接続します。切替後は新しい画像を確認して、操作を許可し直してください。</small>
      <p v-if="protectedMode" data-desktop-protected>管理者画面を共有中です。画面・ロック状態が変わった場合は接続し直し、操作を許可し直してください。</p>
      <label v-if="(!platformBackend||platformBackend==='linux-portal')&&!signinSession" data-virtual-desktop-option><input v-model="virtualScreen" :disabled="!nativeCapabilities.virtual" title="この接続では利用できません" type="checkbox" @change="changeVirtualScreen" />一時的な仮想画面を使う</label>
      <p v-if="sharedVirtualAvailable&&!platformBackend" data-shared-virtual-available>仮想画面を複数の窓で共有できます。</p>
      <div v-if="sharedScreen&&virtualScreen&&sharedVirtualAvailable" data-shared-virtual-mode><label>共有する仮想画面の解像度<input v-model="virtualMode" maxlength="9" placeholder="空欄は既定（例: 1920×1080）" @keydown.enter.prevent="joinVirtualMode" /></label><button data-assistant-action @click="joinVirtualMode">この解像度で接続</button><small>共有する全ての窓で同じ解像度を選んでください。既存の窓とは異なる解像度へ自動変更しません。</small></div>
      <label v-if="virtualScreen&&!platformBackend&&!elevatedScreen&&!signinSession" data-virtual-native-drag-option><input v-model="virtualNativeDragRequested" type="checkbox" @change="changeVirtualNativeDrag" />所有仮想画面のExplorer直接ドラッグを要求する（再接続）</label>
      <p v-if="ready&&virtualScreen&&virtualNativeDragRequested&&!virtualNativeDragReady" data-virtual-native-drag-unavailable>この接続では所有仮想画面の直接ドラッグを利用できません。接続先の対応とファイル転送の許可を確認してください。</p>
      <p v-if="virtualActive" data-virtual-display-active>一時仮想画面を共有中です。最後の共有窓を閉じた後、補助プログラムの終了を確認して画面を解放します。</p>
      <nav>

        <button data-assistant-action :disabled="!ready || !nativeCapabilities.keyframe" title="この接続では利用できません" @click="send({ type: 'keyframe' })">再同期</button
        ><button data-assistant-action @click="close">共有停止</button
        ><label
          ><input v-model="fit" type="checkbox" />画面に合わせる</label
        >
        <details>
          <summary>画質・計測</summary>
          <label
            >プリセット<select aria-label="接続プリセット" @change="preset">
              <option value="">選択…</option>
              <option value="low">低帯域</option>
              <option value="balanced">標準</option>
              <option value="quality">高画質</option>
            </select></label
          >
          <label
            >送信幅の上限<input
              v-model="width"
              aria-label="送信幅の上限"
              type="number"
              min="320"
              max="1920"
          /></label>
          <label
            >fps上限<input v-model="fps" aria-label="fps上限" type="number" min="1" max="30"
          /></label>
          <label
            >JPEG品質<input v-model="quality" aria-label="JPEG品質" type="number" min="20" max="90"
          /></label>
          <label
            >色<select v-model="colorMode" :disabled="!nativeCapabilities.delta || !!platformBackend||signinSession" title="この接続では利用できません" aria-label="送信する色">
              <option value="full">フルカラー</option>
              <option value="rgb565">約6.5万色</option>
              <option value="rgb332">256色</option>
              <option value="gray16">16階調グレー</option>
            </select></label
          >
          <label><input v-model="deltas" :disabled="!nativeCapabilities.delta || !!platformBackend||(sharedScreen&&(!sharedDeltasAvailable||elevatedScreen))" title="この接続では利用できません" type="checkbox" />差分転送</label>
          <label><input v-model="adaptive" :disabled="!nativeCapabilities.delta || sharedScreen||!!platformBackend" title="この接続では利用できません" type="checkbox" />自動画質調整</label>
          <label><input v-model="showCursor" :disabled="!nativeCapabilities.cursor" title="この接続では利用できません" type="checkbox" />共有元のカーソルを表示</label>
          <p>
            幅は縦横比を保った上限、fpsは目標上限です。JPEG品質を下げると文字がにじむ場合があります。
          </p>
          <p>
            減色は細かな色の違いを失い、エージェントの画像認識にも影響します。差分PNGにも適用されます。
          </p>
          <p>
            適用すると共有へ再接続し、操作とエージェント許可を解除します。設定はこのブラウザで{{props.monitorWindow?.independent?"モニター":"マシン"}}ごとに記憶します。
          </p>
          <p v-if="settingNotice" role="status">{{ settingNotice }}</p>
          <button data-assistant-action :disabled="!ready&&!error&&status==='接続中'" @click="reconnectViewing">適用して再接続</button>
        </details>
      </nav>
      <details v-if="ready && (allowMedia || nativeVideo)" data-desktop-media>
        <summary>動画・音声</summary>
        <label v-if="!sharedScreen&&nativeCadence"><input v-model="adaptive" :aria-label="nativeAdaptive?'動画のFPS・帯域・解像度を自動調整':'動画のFPS・帯域を自動調整'" type="checkbox" />動画のFPS・帯域<template v-if="nativeAdaptive">・解像度</template>を自動調整</label>
        <label v-if="sharedScreen&&nativeCadence"><input v-model="adaptive" aria-label="共有動画のFPS・帯域を自動調整" type="checkbox" />動画のFPS・帯域<template v-if="nativeAdaptive">・解像度</template>を自動調整</label>
        <p v-if="sharedScreen&&nativeCadence" data-shared-rate>全viewerの希望を満たすFPS・帯域<template v-if="nativeAdaptive">・解像度</template>で圧縮します。1窓だけ遅い場合は、その窓だけ次のキーフレームから復帰します。画像の自動調整は行いません。<template v-if="nativeAdaptive">固定設定の窓がある間は元の動画解像度を維持します。</template><template v-else>この接続では動画の解像度変更を行いません。</template></p>
        <p v-if="mediaTransport==='native'">{{platformBackend?"接続先のGPUまたはCPU":"接続先のGPU"}}で{{nativeCodecs?"選択した形式":"H.264"}}へ圧縮します。{{ nativeAudio ? "システム音声も要求できます。" : "この接続では音声は含みません。" }}利用できない場合は画像配信へ戻ります。</p>
        <p v-else>
          BのWindowsブラウザで /desktop-host
          を開き、対象と同じモニターを選んで共有を許可してください。
        </p>
        <label><input v-model="requestAudio" type="checkbox" :disabled="mediaTransport==='native'&&!nativeAudio" />システム音声を要求</label>
        <label
          >経路<select v-model="mediaTransport" aria-label="動画の経路" @change="chooseMediaTransport">
            <option v-if="nativeVideo" value="native">{{ platformBackend ? (nativeAudio ? "H.264動画（システム音声対応）" : "H.264動画（音声なし）") : nativeAudio ? "GPU動画（システム音声対応）" : "GPU動画（音声なし）" }}</option>
            <option v-if="allowMedia" value="auto">WebRTC（接続できなければ中継）</option>
            <option v-if="allowMedia" value="relay">圧縮動画を中継</option>
          </select></label
        >
        <label
          >{{ mediaTransport==='native' ? '映像ビットレートの目標(kbps)' : '映像帯域の上限(kbps)' }}<input
            v-model="mediaBitrate"
            aria-label="動画帯域の上限"
            type="number"
            min="128"
            max="12000"
        /></label>
        <label v-if="mediaTransport==='native'&&nativeDatagrams"><input v-model="nativeUdp" type="checkbox" /> UDPを優先（利用できない場合はWSS）</label>
        <span v-if="nativeUdpActive" data-native-datagrams>UDP / {{codecLabel(nativeActualCodec)}}</span>
        <label v-if="mediaTransport==='native'&&nativeCodecs">動画コーデック<select v-model="nativeCodec" aria-label="動画コーデック"><option value="h264">H.264</option><option v-for="codec in (['hevc','av1','h264-444'] as const)" :key="codec" :value="codec" :disabled="!nativeCodecCandidates.includes(codec)">{{codecLabel(codec)}}{{nativeCodecCandidates.includes(codec)?'（GPUで試行）':'（接続先に候補なし）'}}</option></select></label>
        <p v-if="mediaTransport==='native'&&nativeCodecs&&nativeRequestedCodec&&mediaState!=='images'" data-native-codec>要求: {{codecLabel(nativeRequestedCodec)}} / 実際: {{nativeActualCodec?codecLabel(nativeActualCodec):'確認中'}}<span v-if="nativeCodecFallback"> — {{nativeCodecFallback==='decoder'?'このブラウザで復号できないため':'接続先で利用できないため'}}H.264へ復帰</span></p>
        <label v-if="mediaTransport==='native'&&nativeMaxFps===60">動画FPS上限<select v-model="nativeFps" aria-label="動画FPS上限"><option :value="30">30 fps</option><option :value="60">60 fps</option></select></label>
        <button data-assistant-action @click="requestVideo">動画共有を依頼</button
        ><button data-assistant-action @click="stopVideo">動画・音声を停止</button>
        <button data-assistant-action v-if="mediaAudio" @click="toggleSound">
          {{ sound ? "音声を止める" : "音声を再生" }}
        </button>
        <p v-if="nativeAudioState" data-native-audio>システム音声: {{ nativeAudioState==='starting' ? '準備中' : nativeAudioState==='running' ? (sound ? '再生中' : 'ミュート') : nativeAudioState==='unavailable' ? '利用できません' : '停止' }}</p>
        <p data-media-state>
          {{
            {
              images: "画像配信",
              waiting: "Bの共有許可待ち",
              negotiating: "動画を接続中",
              rtc: "WebRTC動画",
              relay: "圧縮動画の中継",
              native: (platformBackend?"":"GPU ")+codecLabel(nativeActualCodec),
            }[mediaState] ?? mediaState
          }}
        </p>
        <p v-if="['native','rtc','relay'].includes(mediaState)" data-video-fps>動画 {{ videoFps.toFixed(1) }} fps（描画実測）</p>
        <p v-if="mediaState==='native' && nativeStats" data-native-video-stats>
          動画 {{nativeStats.width}}×{{nativeStats.height}} · 取得 {{nativeStats.captureMs.toFixed(1)}} / 色変換 {{nativeStats.conversionMs.toFixed(1)}} / 圧縮・待機 {{nativeStats.encodeMs.toFixed(1)}} ms<br />
          送信→描画ACK {{nativeStats.ackMs.toFixed(0)}} ms · 復号・描画 {{nativeStats.decodeMs.toFixed(1)}} ms · ACK待ち {{nativeStats.pending}} / {{nativeStats.window}}枚
        </p>
      </details>
      <div v-if="ready&&monitorLayout&&sharedScreen&&sharedMonitorsScreen&&!elevatedScreen&&(independentScreen||monitorLayout.selected==='all')" data-monitor-windows>
        <label>{{independentScreen?"別窓で開くモニター":"この窓に表示するモニター"}}<select aria-label="この窓に表示するモニター" v-model="localMonitor" @change="changeLocalMonitor"><option value="">全体</option><option v-for="monitor in monitorLayout.monitors" :key="monitor.id" :value="monitor.id">{{monitor.id}} — {{monitor.width}}×{{monitor.height}}</option></select></label>
        <button data-assistant-action :disabled="!canOpenMonitor" @click="openMonitorWindow">選択モニターを別窓で開く</button>
        <p v-if="independentScreen">各モニターを別々に取得・圧縮し、選択したモニターだけを受信します。モニターごとに画質を保存します。同じモニターの窓は同じ設定にしてください。共有方式の切替は、ほかの窓を閉じてから行ってください。</p><p v-else>全モニターの取得・転送を共有し、全モニターの画像を各窓で受信し、選択領域だけ表示します。領域外へのドラッグは表示モニター端で止まります。操作権は1窓ずつ取得してください。モニター別の独立圧縮には対応していません。</p><p role="status">{{monitorWindowNotice}}</p>
      </div>
      <label v-if="ready&&monitorLayout" data-monitor-selector>表示モニター<select v-model="monitorDevice" :disabled="virtualScreen&&!virtualMonitors||props.monitorWindow?.independent||monitorLayout.switchingSupported===false" @change="changeMonitor"><option v-for="monitor in monitorLayout.monitors" :key="monitor.id" :value="monitor.id">{{monitor.id}} — {{monitor.width}}×{{monitor.height}}{{monitor.primary?'（主画面）':''}}{{monitor.scalePercent?' / '+monitor.scalePercent+'%':''}}</option><option value="all" :disabled="virtualScreen||!monitorLayout.allSupported">全モニターをまとめて表示</option></select></label>
      <p v-if="ready&&monitorLayout?.coordinateSpace==='logical'" data-native-monitors>画面配置はOSの論理座標です。<template v-if="monitorLayout.switchingSupported===false">OSで画面選択の記憶が許可されていないため、この共有からの画面切替はできません。</template></p>
      <DesktopFiles v-if="ready&&filesCap&&filesReady&&fileClient" ref="filePanel" :client="fileClient" :can-resume="fileCheckpoints" :durable-resume="durableFileCheckpoints" :durable-folder-resume="durableFolderCheckpoints" :can-folders="foldersCap" :can-resume-folders="folderCheckpoints" :machine-id="props.machineId" @grant-change="fileGranted=$event" />
      <p v-if="virtualActive&&virtualMonitors" data-virtual-monitor-selection>物理モニターを選ぶと、この窓の仮想画面共有を終了して閲覧から接続し直します。操作許可は引き継ぎません。独立配信に対応する接続先では、別の窓の仮想共有を維持して選択したモニターを配信します。</p>
      <DesktopNativeTransfer v-if="ready&&filesCap&&filesReady&&fileClient&&!secureDesktop&&!elevatedScreen&&nativeTransferSourceAllowed&&!platformBackend" ref="nativeTransfer" :files="fileClient" :granted="fileGranted" :input-enabled="control" @fallback="nativeFallback" @handoff="nativeHandoff" @release="relinquish" />
      <details v-if="ready && microphoneAvailable" data-desktop-microphone>
        <summary>マイク入力</summary>
        <p v-if="protectedMicrophone">管理者画面の共有中も、通常ユーザーの権限で固定の仮想デバイスへ転送します。初回の準備には時間がかかる場合があります。ロック・画面切替で停止します。</p>
        <p v-if="sharedScreen">複数窓での共有中は、1つの窓からだけマイクを送信できます。切り替える場合は、送信中の窓で停止してください。</p>
        <p>このPCのマイクを接続先の仮想オーディオデバイスへ送ります。接続先アプリで、そのデバイスの録音側を選んでください。</p>
        <button data-assistant-action type="button" :disabled="!microphonePipeReady || !['stopped','unavailable'].includes(microphoneState)" @click="startMicrophone">マイク転送を開始</button>
        <button data-assistant-action type="button" :disabled="['stopped','unavailable'].includes(microphoneState)" @click="microphoneClient?.stop()">マイク転送を停止</button>
        <p data-microphone-codec>{{microphoneCodec}}</p>
        <p data-microphone-state>{{ microphoneState==='running'?'マイク転送中':microphoneState==='preparing'?'マイクの許可・準備中':microphoneState==='starting'?'接続先を準備中':microphoneState==='unavailable'?'マイクを利用できません。両端の許可と仮想デバイスを確認してください。':'マイク停止' }}</p>
      </details>
      <details v-if="ready && allowClipboard" data-desktop-clipboard>
        <summary>クリップボード{{ richClipboard ? "（テキスト・画像・書式）" : "（テキスト）" }}</summary>
        <p>
          PC全体のクリップボードを扱います。8192文字まで。同期はこの窓が前面の間だけ動き、同時変更時はAを優先します。
        </p>
        <button data-assistant-action @click="setClipboardGrant(!(clipboardGranted || clipWanted))">
          {{ clipboardGranted || clipWanted ? "クリップボード共有を解除" : "クリップボード共有を許可" }}
        </button>
        <textarea
          v-model="clipboardText"
          aria-label="共有するクリップボードのテキスト"
          maxlength="8192"
          :disabled="!clipboardGranted"
        />
        <button data-assistant-action :disabled="!clipboardGranted" @click="transferClipboard('read')">
          共有元から取得</button
        ><button data-assistant-action :disabled="!clipboardGranted || !allowed" @click="transferClipboard('write')">
          共有元へ送信
        </button>
        <button data-assistant-action :disabled="!clipboardGranted||(!clipboardSync&&!clipStartPending&&richBusy)" @click="toggleClipboardSync">
          {{ clipboardSync || clipStartPending ? "自動同期を停止" : "双方向の自動同期を開始" }}
        </button>
        <div v-if="richClipboard" data-rich-clipboard>
          <p>PNG画像とHTMLの表・書式を転送します。画像2MiB、テキスト/HTML/RTF各512KiB、全体4MiBまで。RTFの貼り付けはブラウザの対応に従います。</p>
          <button data-assistant-action :disabled="!clipboardGranted||!richPipeReady||richBusy||clipboardSync" @click="transferRichClipboard('read')">画像・書式を手元へコピー</button>
          <button data-assistant-action :disabled="!clipboardGranted||!allowed||!richPipeReady||richBusy||clipboardSync" @click="transferRichClipboard('write')">画像・書式を共有元へ送信</button>
          <label><input v-model="richSyncMode" type="checkbox" :disabled="clipboardSync||richBusy||!richPipeReady" />画像・書式も自動同期する</label>
          <button data-assistant-action v-if="richBusy" @click="cancelRichFromUi()">画像・書式の転送を取り消す</button>
        </div>
        <p role="status">{{ clipboardNotice }}</p>
      </details>
      <details v-if="nativeCapabilities.agent && ready && allowed && !secureDesktop && (!endpointEncrypted || endpointAgentAvailable)" data-agent-access>
        <summary>エージェント連携</summary>
        <p>
          この共有画面の取得・PC操作を最大2分許可します。取得画像をモデルへ渡す用途を含みます。発行コードは30秒以内・1回だけ使用できます。
        </p>
        <template v-if="endpointEncrypted">
          <p>接続先PCで登録したエージェントの鍵を選びます。CLIでは別途確認した接続先PCの指紋も指定してください。</p>
          <label>許可するエージェント<select v-model="endpointAgentSelected" :disabled="endpointAgentBusy" aria-label="許可するエージェント"><option v-for="peer in endpointAgentPeers" :key="peer.fingerprint" :value="peer.fingerprint">{{ peer.label }} / {{ peer.fingerprint }}</option></select></label>
          <button data-assistant-action :disabled="endpointAgentBusy" @click="refreshAgentPeers">候補を更新</button>
          <p v-if="!endpointAgentPeers.length">接続先PCの暗号化接続の設定で、エージェントの指紋を登録してください。</p>
        </template>
        <button data-assistant-action :disabled="endpointEncrypted && (endpointAgentBusy || !endpointAgentSelected)" @click="grantAgentAccess">
          エージェントへの画面提供・操作を許可
        </button>
        <button data-assistant-action v-if="agentExpires || endpointAgentBusy" @click="revokeAgentAccess">
          エージェント許可を取り消す
        </button>
        <input
          v-if="agentTicket"
          :value="agentTicket"
          readonly
          aria-label="エージェント接続コード"
        />
        <p v-if="endpointAgentNotice" role="status">{{ endpointAgentNotice }}</p>
        <p v-if="agentActive">
          エージェントが操作中です。操作を引き取るか、共有を停止すると失効します。
        </p>
      </details>
      <section v-if="displayModes.length" data-desktop-display>
        <label
          ><input
            v-model="maximumDisplay"
            :disabled="elevatedScreen || sharedScreen"
            type="checkbox"
            @change="toggleDisplay"
          />接続先を最大解像度にする</label
        >
        <p>
          {{virtualActive?"共有中の所有仮想画面":"共有元の実ディスプレイ"}}を、対応する中で画素数が最大の解像度へ変更します。窓のサイズでは解像度を下げません。表示の拡縮は「画面に合わせる」で別に選べます。変更ごとに再接続して操作許可を解除します。{{virtualActive?"最後の共有窓の終了後に所有仮想画面を削除・解放します。":"共有終了時に元の解像度へ復元を試みます。"}}
        </p>
        <p v-if="activeSettings?.display" data-applied-display>
          {{ activeSettings.display.width }}×{{ activeSettings.display.height }} — {{ fit ? '画面に合わせて表示' : '1画素＝1 CSS px' }}
        </p>
      </section>
      </div>
      <div
        ref="screenElement"
        data-desktop-screen
        class="screen"
        :class="{ controlling: control, actual: !fit }"
      >
        <div class="monitor-viewport" :class="{cropped:!!crop}" :style="viewportSize" :data-monitor-viewport="crop?localMonitor:undefined">
        <canvas
          ref="canvas"
          tabindex="0"
          aria-label="共有画面"
          :data-rendered-frames="rendered"
          :data-video-frames="videoFrames"
          :data-frame-info="info ? JSON.stringify(info) : undefined"
          :style="[canvasSize,{cursor:control&&separateCursor?'none':undefined}]"
          @pointerdown.prevent="pointer($event, 'down')"
          @pointermove="pointer($event, 'move')"
          @pointerup.prevent="pointer($event, 'up')"
          @pointercancel="relinquish"
          @mousedown.prevent.stop
          @mouseup.prevent.stop
          @auxclick.prevent.stop
          @contextmenu.prevent.stop
          @wheel.prevent="wheel"
          @blur="canvasBlur"
        />
        <canvas v-if="separateCursor" ref="cursorCanvas" class="cursor-overlay" :style="canvasSize" aria-hidden="true" data-remote-cursor />
        </div>
        <span v-if="!info" class="cover">{{ status }}{{ error ? " — " + error : "" }}</span>
      </div>
      <div v-show="infoOpen || control" class="desktop-input" :class="{ 'input-collapsed': inputCollapsed }">
      <div class="viewer-input-row">
      <form v-show="!inputCollapsed"
        @submit.prevent="submitText"
      >
        <input
          ref="textInput"
          :type="secureDesktop ? 'password' : 'text'"
          autocomplete="off"
          v-model="text"
          :disabled="!control"
          maxlength="1024"
          aria-label="確定した文字を送る"
          :placeholder="secureDesktop ? 'Windowsの認証画面に送る文字（保存しません）' : '日本語はここで変換を確定'"
        /><button data-assistant-action :disabled="!control || !text">文字を送る</button>
      </form>
      <button data-assistant-feature type="button" class="viewer-collapse-button" :aria-expanded="!inputCollapsed"
        :aria-label="inputCollapsed ? '文字入力欄を表示' : '文字入力欄を畳む'"
        :title="inputCollapsed ? '文字入力欄を表示' : '文字入力欄を畳む'"
        @click="toggleTextInput">{{ inputCollapsed ? '▴' : '▾' }}</button>
      </div>
      <footer v-show="infoOpen && !inputCollapsed">
        <span>{{
          control
            ? "入力はBのPC全体に届きます。Escを2回続けて押すと操作を解除。"
            : "閲覧専用。操作にはBの事前許可が必要です。"
        }}</span
        ><output data-desktop-metrics
          >{{ mediaState!=='images' ? '画像: ' : '' }}{{ stats.fps.toFixed(1) }} fps · {{ stats.mbps.toFixed(2) }} Mbps · relay→描画ACK p95
          {{ stats.ackP95Ms.toFixed(0) }} ms · 取得 {{ info?.timing==='unavailable'||info?.timing==='encode-only'?"—":info?.captureMs.toFixed(1) ?? "—" }} / encode
          {{ info?.timing==='unavailable'?"—":info?.encodeMs.toFixed(1) ?? "—" }} / 描画 {{ drawMs.toFixed(1) }} ms · 入力ACK
          {{ inputAckMs.toFixed(0) }} ms</output
        >
      </footer>
      </div>
    </section>
  </Teleport>
</template>

<style scoped>
.desktop-window {
  position: fixed;
  box-sizing: border-box;
  z-index: 180;
  width: min(1100px, calc(100vw - 64px));
  height: min(780px, calc(100vh - 80px));
  min-width: 320px;
  min-height: 280px;
  resize: both;
  overflow: hidden;
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px 12px;
  background: var(--soda-bg, #1e1f29);
  color: var(--soda-fg, #f8f8f2);
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 12px;
  box-shadow: 0 18px 48px rgba(0, 0, 0, 0.52);
}
.desktop-controls,
.desktop-input,
.desktop-alert {
  position: absolute;
  z-index: 2;
  padding: 10px 12px;
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 10px;
  background: color-mix(in srgb, var(--soda-menu-bg, #282a36) 94%, transparent);
  backdrop-filter: blur(6px);
  box-shadow: 0 12px 32px rgba(0, 0, 0, 0.42);
}
.desktop-controls {
  top: 52px;
  right: 12px;
  width: min(640px, calc(100% - 28px));
  max-height: calc(100% - 140px);
  overflow: auto;
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.desktop-input {
  left: 12px;
  right: 12px;
  bottom: 12px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.desktop-alert {
  top: 52px;
  left: 12px;
  max-width: calc(100% - 28px);
}
[data-desktop-reconnect] {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.desktop-alert p + [data-desktop-reconnect] {
  margin-top: 6px;
}
.desktop-window > header {
  flex: 0 0 auto;
  z-index: 3;
  padding: 6px 10px;
  border-radius: 9px;
  background: var(--soda-menu-bg, #282a36);
  border: 1px solid var(--soda-menu-border, #44475a);
}
.desktop-window.maximized {
  padding: 0;
  gap: 0;
  border: 0;
  border-radius: 0;
  min-width: 0;
  min-height: 0;
  resize: none;
}
.desktop-window.maximized > header {
  position: absolute;
  top: 10px;
  right: 10px;
  max-width: calc(100% - 32px);
  padding: 6px 10px;
  background: color-mix(in srgb, var(--soda-menu-bg, #282a36) 92%, transparent);
  backdrop-filter: blur(6px);
  border-radius: 9px;
  cursor: default;
}
.desktop-window.maximized > header strong {
  max-width: 200px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.viewer-toolbar-content {
  display: contents;
}
.viewer-collapse-button {
  width: 28px;
  height: 28px;
  min-width: 28px;
  min-height: 28px;
  padding: 0;
  flex: 0 0 28px;
}
.desktop-window > header.toolbar-collapsed {
  position: absolute;
  top: 10px;
  right: 10px;
  padding: 3px;
  background: color-mix(in srgb, var(--soda-menu-bg, #282a36) 92%, transparent);
  border-radius: 8px;
  cursor: default;
}
.viewer-input-row {
  display: flex;
  align-items: center;
  gap: 6px;
}
.viewer-input-row form {
  flex: 1;
  min-width: 0;
}
.desktop-input.input-collapsed {
  left: auto;
  padding: 3px;
  border-radius: 8px;
}
.desktop-window.maximized > .screen {
  position: absolute;
  inset: 0;
  border: 0;
  border-radius: 0;
  scrollbar-gutter: auto;
}
header,
nav,
form {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
}
header {
  cursor: move;
  touch-action: none;
}
header strong {
  flex: 1;
  font-size: 13.5px;
}
header span {
  font-weight: 600;
  font-size: 12px;
}
.desktop-window button,
.desktop-window select,
.desktop-window input {
  font: inherit;
  font-size: 12px;
  color: var(--soda-fg, #f8f8f2);
  background: var(--soda-bg, #1e1f29);
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 7px;
  padding: 5px 10px;
}
.desktop-window button {
  cursor: pointer;
  white-space: nowrap;
}
.desktop-window button:hover:not(:disabled) {
  background: var(--soda-menu-hover-bg, #343746);
  border-color: color-mix(in srgb, var(--soda-accent, #62d8bd) 45%, var(--soda-menu-border));
}
.desktop-window button:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
p {
  margin: 0;
  font-size: 12px;
  line-height: 1.5;
}
.screen {
  position: relative;
  flex: 1;
  min-height: 0;
  overflow: auto;
  scrollbar-gutter: stable;
  background: #0d0e14;
  border: 2px solid color-mix(in srgb, var(--soda-menu-border, #44475a) 75%, transparent);
  border-radius: 10px;
}
.screen.controlling {
  border-color: var(--soda-accent, #62d8bd);
}
.screen:not(.actual) {
  overflow: hidden;
  scrollbar-gutter: auto;
}
.screen:not(.actual) canvas {
  position: absolute;
  top: 50%;
  left: 50%;
  transform: translate(-50%, -50%);
}
canvas {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: fill;
  touch-action: none;
}
.actual canvas {
  max-width: none;
  max-height: none;
}
.cover {
  position: absolute;
  inset: 0;
  display: grid;
  place-content: center;
  background: var(--soda-bg, #1e1f29);
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 78%, transparent);
  padding: 20px;
}
footer {
  display: flex;
  flex-direction: column;
  gap: 4px;
  font-size: 11px;
}
form input {
  flex: 1;
  min-width: 80px;
}
details input[type="number"] {
  width: 72px;
}
details p {
  max-width: 640px;
  font-size: 12px;
}
.target {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.cursor-overlay {
  pointer-events: none;
  z-index: 1;
}
.screen.actual .cursor-overlay {
  position: absolute;
  left: 0;
  top: 0;
  margin: 0;
}
</style>

<style scoped>
.desktop-window.embedded {
  position: relative;
  inset: auto;
  width: 100%;
  height: 100%;
  min-width: 0;
  min-height: 0;
  resize: none;
  z-index: auto;
  box-shadow: none;
  border: 0;
  border-radius: 0;
}
.embedded > header {
  cursor: default;
}
.embedded > header strong {
  flex: 0 1 auto;
  max-width: 40%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>

<style scoped>
.monitor-viewport:not(.cropped){display:contents;}
.monitor-viewport.cropped{position:relative;overflow:hidden;flex:none;}
.screen:not(.actual) .monitor-viewport.cropped{position:absolute;top:50%;left:50%;transform:translate(-50%,-50%);}
.screen .monitor-viewport.cropped canvas{position:absolute;transform:none;max-width:none;max-height:none;}
</style>
