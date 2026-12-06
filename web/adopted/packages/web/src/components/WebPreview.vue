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
.preview-window { position:relative; width:100%; height:100%; min-width:0; box-sizing:border-box; display:flex; flex-direction:column; gap:8px; padding:12px; border:1px solid var(--soda-menu-border); background:var(--soda-bg); color:var(--soda-fg); box-shadow:0 8px 32px #0006; min-height:0; }
.preview-controls { min-height:0; overflow:auto; }
.has-app .preview-controls { position:absolute; top:48px; right:8px; z-index:3; width:min(640px,calc(100% - 34px)); max-height:calc(100% - 80px); overflow:auto; padding:8px; background:var(--soda-bg); border:1px solid var(--soda-menu-border); }
.preview-window.soda-viewport-maximized { padding:0; gap:0; border:0; }
.soda-viewport-maximized > header { position:absolute; top:8px; right:8px; z-index:4; max-width:calc(100% - 32px); padding:4px 8px; border-radius:4px; background:var(--soda-bg); }
.soda-viewport-maximized > iframe { position:absolute; inset:0; width:100%; height:100%; border:0; box-sizing:border-box; }
header, nav, .preview-apps, form { display:flex; align-items:center; gap:8px; flex-wrap:wrap; }
header strong { flex:1; } .preview-tools p, .preview-help { margin:4px 0; font-size:12px; } code { display:block; overflow-wrap:anywhere; user-select:all; margin:6px 0; }
iframe { flex:1; width:100%; min-height:0; border:1px solid var(--soda-menu-border); background:white; } .preview-empty { flex:1; padding:24px; } input { max-width:180px; } .preview-help { opacity:.8; }
</style>
