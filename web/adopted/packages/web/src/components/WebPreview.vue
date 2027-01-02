<script setup lang="ts">
import "./viewportMaximize.css";
import { useViewportMaximize } from "./useViewportMaximize.js";
import { computed, nextTick, ref, watch, watchEffect } from "vue";
import type { PreviewOwnerView } from "../../../../../src/components/usePreviewOwner";
const props=defineProps<{owner?:PreviewOwnerView;visible:boolean;problem:string;sourcePane:string;panes:readonly {id:string;label?:string|null;title?:string|null}[]}>();
const emit=defineEmits<{"update:sourcePane":[value:string]}>();
const sourcePane=computed({get:()=>props.sourcePane,set:(value:string)=>emit('update:sourcePane',value)});
const surface=ref<HTMLElement>();const maximized=useViewportMaximize(surface),infoOpen=ref(false);
let maximizeIntent=0;
async function toggleMaximize(){
 const intent=++maximizeIntent,el=surface.value,focus=document.activeElement;
 maximized.value=!maximized.value;const wanted=maximized.value;
 if(wanted)infoOpen.value=false;
 await nextTick();
 if(intent===maximizeIntent && props.visible && maximized.value===wanted && el && el===surface.value && el.isConnected &&
   (document.activeElement===focus || document.activeElement===el))el.focus({preventScroll:true});
}
function maximizeKey(event:KeyboardEvent){if(event.key==='Escape'&&maximized.value){event.preventDefault();event.stopPropagation();maximizeIntent++;maximized.value=false;}}
const previewPanel=ref<HTMLElement>(),permissionAction=ref<HTMLButtonElement>();
watchEffect(()=>{if(props.owner){props.owner.previewPanel=previewPanel.value;props.owner.permissionAction=permissionAction.value;}});
const viewer=computed(()=>props.owner?.viewer),busy=computed(()=>props.owner?.busy ?? false),feedback=computed(()=>props.problem||props.owner?.feedback||''),
 helperFailure=computed(()=>props.owner?.helperFailure||''),helperStarting=computed(()=>props.owner?.helperStarting??false),
 opening=computed(()=>props.owner?.opening),displays=computed(()=>props.owner?.displays ?? new Map()),
 mountedViews=computed(()=>props.owner?.mountedViews ?? []),permission=computed(()=>props.owner?.permission),
 permitWaiting=computed(()=>!props.owner||props.owner.permitWaiting),manualOptions=computed(()=>props.owner?.manualOptions),apps=computed(()=>props.owner?.apps??[]);
const name=computed({get:()=>props.owner?.name??'web',set:(value:string)=>{if(props.owner)props.owner.name=value;}});
const port=computed({get:()=>props.owner?.port??5173,set:(value:number)=>{if(props.owner)props.owner.port=value;}});
const selectedDisplay=computed({get:()=>props.owner?.selectedDisplay,set:(value:string|undefined)=>{if(props.owner)props.owner.selectedDisplay=value;}});
const allowedPane=computed(()=>!!permission.value),current=computed(()=>selectedDisplay.value ? displays.value.get(selectedDisplay.value) : undefined);
let autoAttempted=false;
watch([()=>props.visible,()=>props.owner],([visible,owner])=>{if(visible&&owner&&!autoAttempted){autoAttempted=true;void owner.grant();}if(!visible){maximizeIntent++;maximized.value=false;}},{immediate:true});
watch(feedback,value=>{if(value)infoOpen.value=true;});
</script>
<template>
  <section ref="surface" class="preview-window" :class="{ 'soda-viewport-maximized': maximized, 'has-app': !!current }" :popover="maximized ? 'manual' : undefined" tabindex="-1" role="region" aria-label="Webプレビュー" data-web-preview @keydown.capture="maximizeKey">
    <header><strong>Webプレビュー</strong><button data-assistant-feature v-if="current" :aria-expanded="infoOpen" @click="infoOpen = !infoOpen">情報・設定</button><button data-assistant-action :aria-pressed="maximized" @click="toggleMaximize">{{ maximized ? "元に戻す" : "最大化" }}</button></header>
    <div v-show="!current || infoOpen" ref="previewPanel" class="preview-controls" tabindex="-1">
    <label>表示元のペイン <select v-model="sourcePane" aria-label="表示元のペイン"><option value="">自動選択</option><option v-for="p in panes" :key="p.id" :value="p.id">{{ p.label || p.title || p.id.slice(0,8) }}</option></select></label>
    <div class="preview-tools">
      <template v-if="!allowedPane"><p>このpaneの開発アプリを表示します。PC側で補助プログラムを動かします。</p><button ref="permissionAction" data-assistant-action :disabled="permitWaiting" @click="owner?.grant()">このpaneでエージェントからの表示を許可</button></template>
      <template v-else><span>{{ viewer?.helperConnected ? "ブラウザPCのhelperに接続済み" : helperStarting ? "helperを自動起動しています…" : "ブラウザPCのhelperが未接続です" }}</span><button ref="permissionAction" data-assistant-action @click="owner?.revoke()">許可を取り消す</button><template v-if="!viewer?.helperConnected && !helperStarting"><p>このブラウザPCでhelperを自動起動できませんでした。</p><p v-if="helperFailure" role="status" data-preview-helper-failure>{{ helperFailure }}</p><button data-assistant-action @click="owner?.retryHelper()">helperの自動起動を再試行</button><button v-if="!permission?.manual" data-assistant-action @click="owner?.manualHelper()">手動で接続</button><button v-else data-assistant-action @click="owner?.checkManualHelper()">接続を確認</button><p>このブラウザを使うPCのsodactlでログインしてから実行してください。</p><template v-if="manualOptions"><code data-preview-helper-login>{{ manualOptions.login }}</code><code data-preview-helper-command>{{ manualOptions.helper }}</code></template></template></template>
      <form @submit.prevent="owner?.registerApp(true,true)"><input v-model="name" aria-label="アプリ名" maxlength="80" :disabled="!owner"><input v-model.number="port" aria-label="ポート" type="number" min="1" max="65535" :disabled="!owner"><button data-assistant-action :disabled="busy || !!opening || !viewer">{{ viewer?.helperConnected ? "登録して開く" : "登録" }}</button></form>
      <div class="preview-apps"><span v-for="app in apps" :key="app.id">{{ app.name }} :{{ app.port }} <button data-assistant-action :disabled="!viewer?.helperConnected || !!opening || busy || app.state === 'stopped'" @click="owner?.openApp(app)">開く</button></span></div>
      <p v-if="feedback" role="alert">{{ feedback }}</p>
    </div>
    <nav v-if="displays.size"><select v-model="selectedDisplay" aria-label="表示するアプリ"><option v-for="[id,item] in displays" :key="id" :value="id">{{ item.name }}</option></select><button data-assistant-action @click="owner?.refreshDisplay()">更新</button><button data-assistant-action @click="owner?.closeDisplay()">表示を閉じる</button><a v-if="owner?.externalOrigin()" :href="owner?.externalOrigin()" target="_blank" rel="noopener noreferrer">別タブで開く</a></nav>
    <p class="preview-help">初回はこのSodashitsuサイトへの「ローカルネットワークアクセス」を許可してください。表示されない場合は別タブで開くか、ブラウザのサイト権限を確認してください。</p>
    </div>
    <iframe v-for="item in mountedViews" :key="item.request" :ref="node => owner?.bindFrame(item,node)" v-show="item.stage === 'active' && selectedDisplay === item.request" :title="item.name || 'Webプレビューアプリ'" sandbox="allow-scripts allow-same-origin allow-forms allow-downloads" referrerpolicy="no-referrer" :allow="`local-network-access ${item.origin}; local-network ${item.origin}; loopback-network ${item.origin}`" data-preview-frame @load="event => owner?.appLoaded(item,event)" />
    <p v-if="!current" class="preview-empty">{{ opening ? "アプリを開いています…" : viewer?.helperConnected ? "ポートを指定して「登録して開く」を押すか、登録済みアプリを開いてください。" : "ブラウザPCのhelperを接続すると、登録したアプリを開けます。" }}</p>
  </section>
</template>
<style scoped>
.preview-window {
  position: relative;
  width: 100%;
  height: 100%;
  min-width: 0;
  min-height: 0;
  box-sizing: border-box;
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 14px 18px;
  background: var(--soda-bg, #1e1f29);
  color: var(--soda-fg, #f8f8f2);
}
.preview-window > header {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  padding-bottom: 10px;
  border-bottom: 1px solid var(--soda-menu-border, #44475a);
}
.preview-window > header strong {
  flex: 1;
  font-size: 14.5px;
}
.preview-controls {
  min-height: 0;
  overflow: auto;
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 14px 16px;
  background: var(--soda-menu-bg, #282a36);
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 12px;
  font-size: 12.5px;
}
.has-app .preview-controls {
  position: absolute;
  top: 52px;
  right: 14px;
  z-index: 3;
  width: min(640px, calc(100% - 28px));
  max-height: calc(100% - 76px);
  box-shadow: 0 16px 40px rgba(0, 0, 0, 0.45);
}
.preview-window.soda-viewport-maximized {
  padding: 0;
  gap: 0;
  border: 0;
}
.soda-viewport-maximized > header {
  position: absolute;
  top: 10px;
  right: 10px;
  z-index: 4;
  max-width: calc(100% - 32px);
  padding: 6px 10px;
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 9px;
  background: color-mix(in srgb, var(--soda-menu-bg, #282a36) 92%, transparent);
  backdrop-filter: blur(6px);
}
.soda-viewport-maximized > iframe {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  border: 0;
  border-radius: 0;
  box-sizing: border-box;
}
.preview-tools {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
nav,
.preview-apps,
form {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.preview-apps > span {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  padding: 4px 10px;
  border-radius: 8px;
  background: var(--soda-bg, #1e1f29);
  border: 1px solid var(--soda-menu-border, #44475a);
  font-size: 12px;
}
.preview-window button,
.preview-window select,
.preview-window input {
  font: inherit;
  font-size: 12.5px;
  color: var(--soda-fg, #f8f8f2);
  background: var(--soda-bg, #1e1f29);
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 7px;
  padding: 6px 10px;
}
.preview-window button {
  cursor: pointer;
  white-space: nowrap;
}
.preview-window button:hover:not(:disabled) {
  background: var(--soda-menu-hover-bg, #343746);
  border-color: color-mix(in srgb, var(--soda-accent, #62d8bd) 45%, var(--soda-menu-border));
}
.preview-window button:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
.preview-window a {
  color: var(--soda-accent, #62d8bd);
  text-decoration: none;
  font-size: 12px;
}
.preview-window a:hover {
  text-decoration: underline;
}
.preview-tools p,
.preview-help {
  margin: 0;
  font-size: 12px;
  line-height: 1.55;
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 74%, transparent);
}
code {
  display: block;
  overflow-wrap: anywhere;
  user-select: all;
  padding: 8px 10px;
  border-radius: 8px;
  background: var(--soda-bg, #1e1f29);
  border: 1px solid var(--soda-menu-border, #44475a);
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 12px;
}
iframe {
  flex: 1;
  width: 100%;
  min-height: 0;
  border: 1px solid var(--soda-menu-border, #44475a);
  border-radius: 10px;
  background: white;
}
.preview-empty {
  flex: 1;
  display: grid;
  place-items: center;
  padding: 28px;
  margin: 0;
  border-radius: 12px;
  border: 1px dashed var(--soda-menu-border, #44475a);
  background: color-mix(in srgb, var(--soda-menu-bg, #282a36) 45%, transparent);
  color: color-mix(in srgb, var(--soda-fg, #f8f8f2) 66%, transparent);
  font-size: 13px;
  text-align: center;
}
input {
  max-width: 190px;
}
</style>
