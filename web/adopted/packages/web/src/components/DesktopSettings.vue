<script setup lang="ts">
import {inject,onBeforeUnmount,ref,watch} from "vue";
import type {DesktopPermissions,DesktopSettingsResult} from "@sodashitsu/protocol";
import {NativeDesktopKey} from "../injection.js";
import DesktopEndpointSettings from "./DesktopEndpointSettings.vue";
import {useMachinesStore} from "../store/machines.js";
import type {UUID} from "../../../../../src/protocol";
import {OperationError} from "../../../../../src/client";
const props=withDefaults(defineProps<{active?:boolean}>(),{active:true});
const port=inject(NativeDesktopKey,undefined),machines=useMachinesStore();
const capabilities={monitors:true,virtual:false,resize:false,protected:false,microphone:true,audio:true,files:true,endpoint:true} as const;
const state=ref<Omit<DesktopSettingsResult,"nativePlatform">&{nativePlatform?:DesktopSettingsResult["nativePlatform"]|"windows"|"unsupported"}>(),revision=ref<UUID|null>(null);
const draft=ref<DesktopPermissions>({enabled:false,allowInput:false,allowClipboard:false,allowDisplayResize:false,allowAudio:false});
const busy=ref(false),message=ref("");let generation=0;
onBeforeUnmount(()=>{generation++;});
watch([()=>props.active,()=>machines.selectedId],async ([active,machine])=>{
 const current=++generation;state.value=undefined;if(!active||machine!=="local"||!port)return;
 message.value="";
 try{
  const result=await port.getSettings();if(current!==generation)return;
  revision.value=result.revision;
  draft.value={...result.policy,allowDisplayResize:false};
  state.value={permissions:draft.value,supported:result.supported,canConfigure:result.canConfigure,nativePlatform:result.nativePlatform,
   setupMessage:"OSの共有許可と利用可能な画面は接続時に確認します。"};
 }catch{if(current===generation)message.value="デスクトップ共有の設定を取得できません。";}
},{immediate:true});
watch([()=>draft.value.allowElevated,()=>draft.value.fileRoot],()=>{if(draft.value.allowProtectedFiles&&(!draft.value.allowElevated||!draft.value.fileRoot?.trim()))draft.value.allowProtectedFiles=false;});
watch([()=>draft.value.allowElevated,()=>draft.value.allowMicrophone,()=>draft.value.microphoneEndpoint],()=>{if(draft.value.allowProtectedMicrophone&&(!draft.value.allowElevated||!draft.value.allowMicrophone||!draft.value.microphoneEndpoint?.trim()))draft.value.allowProtectedMicrophone=false;});
async function save(){
 if(busy.value||!state.value?.canConfigure||!port||machines.selectedId!=="local")return;
 busy.value=true;const current=generation;message.value="";
 try{
  const result=await port.setSettings(revision.value,{
   enabled:draft.value.enabled,
   allowInput:draft.value.allowInput,
   allowClipboard:draft.value.allowClipboard,
   allowAudio:draft.value.allowAudio===true,
   allowMonitors:draft.value.allowMonitors===true,
   allowMicrophone:draft.value.allowMicrophone===true,
   ...(draft.value.microphoneEndpoint?.trim()?{microphoneEndpoint:draft.value.microphoneEndpoint.trim()}:{}),
   allowSystemAudio:draft.value.allowSystemAudio===true,
   ...(draft.value.fileRoot?.trim()?{fileRoot:draft.value.fileRoot.trim()}:{}),
  });
  if(current!==generation)return;revision.value=result.revision;
  draft.value={...result.policy,allowDisplayResize:false};
  state.value={...state.value,permissions:draft.value,canConfigure:result.canConfigure,supported:result.supported,nativePlatform:result.nativePlatform};
  message.value="保存しました。共有中の場合はいったん停止します。再接続すると新しい許可が反映されます。";
 }catch(error){if(current===generation){
  if(error instanceof OperationError && error.code==='outcome_unknown'){
   message.value="保存結果を確認できません。設定を読み直します。";
   try{const result=await port.getSettings();if(current===generation){revision.value=result.revision;draft.value={...result.policy,allowDisplayResize:false};state.value={...state.value!,permissions:draft.value,canConfigure:result.canConfigure,supported:result.supported,nativePlatform:result.nativePlatform};}}catch{/* Keep outcome unknown; never replay the write. */}
  }else message.value="保存できませんでした。共有するPCのlocalhost画面で設定を確認してください。";
 }}
 finally{busy.value=false;}
}
</script>
<template>
  <section class="settings-section" aria-labelledby="settings-desktop-sharing">
    <h3 id="settings-desktop-sharing" class="settings-heading">デスクトップ共有</h3>
    <p>このPCの画面を、接続済みのSodashitsuへ共有する許可です。</p>
    <p v-if="machines.selectedId !== 'local'">共有するPC自身のlocalhost画面で設定してください。</p>
    <p v-if="state && !state.canConfigure">
      変更するには、共有するPCのlocalhostの画面、または端末版から設定を開いてください。
    </p>
    <p v-if="state?.setupMessage">{{state.setupMessage}}</p>
    <p v-if="state && !state.supported && !state.nativePlatform">
      同梱のWindows補助プログラムが利用できません。WindowsまたはWSLで使用してください。
    </p>
    <fieldset :disabled="busy || !state?.canConfigure">
      <label
        ><input
          v-model="draft.enabled"
          type="checkbox"
          :disabled="!state?.supported && !draft.enabled"
        />画面共有を許可</label
      >
      <label
        ><input v-model="draft.allowInput" type="checkbox" />マウス・キーボードの操作を許可</label
      >
      <label><input :title="!state?.supported || (state?.nativePlatform!=='linux-portal' && state?.nativePlatform!=='linux-x11' && state?.nativePlatform!=='windows') ? 'この接続では利用できません' : undefined" :disabled="!state?.supported || (state?.nativePlatform!=='linux-portal' && state?.nativePlatform!=='linux-x11' && state?.nativePlatform!=='windows')" v-model="draft.allowClipboard" type="checkbox" />クリップボードを許可</label>
      <label><input :title="!state?.supported || (state?.nativePlatform!=='linux-x11' && state?.nativePlatform!=='windows') ? 'この接続では利用できません' : undefined" :disabled="!state?.supported || (state?.nativePlatform!=='linux-x11' && state?.nativePlatform!=='windows')" v-model="draft.allowAudio" type="checkbox" />システム音声の共有を許可</label>
      <label><input :disabled="!capabilities.monitors" v-model="draft.allowMonitors" type="checkbox" />{{state?.nativePlatform?"OSで許可したモニターの一覧・切替を許可":"全モニターの共有と切替を許可"}}</label>
      <label v-if="state?.nativePlatform==='linux-portal'"><input title="この接続では利用できません" :disabled="!capabilities.virtual" v-model="draft.allowVirtualDisplay" type="checkbox" />OS Portalによる一時仮想画面の作成を許可</label>
      <p v-if="state?.nativePlatform==='linux-portal'&&draft.allowVirtualDisplay">VIRTUAL sourceに対応するPortalが必要です。OSの選択・許可画面で承認した仮想画面だけを共有し、通常画面へ代替しません。</p>
      <label v-if="state?.nativePlatform==='macos-sck'"><input title="この接続では利用できません" :disabled="!capabilities.resize" v-model="draft.allowDisplayResize" type="checkbox" />選択したディスプレイの解像度変更を許可</label>
      <template v-if="!state?.nativePlatform">
      <p v-if="draft.allowUnlock || draft.allowElevated || draft.allowVirtualDisplay" data-desktop-helper-lifetime>権限が必要な補助プログラムは、操舵室サーバーの稼働中だけ動き、サーバー停止で終了します。初回は接続先Windowsで準備と権限の確認を行ってください。Windowsサービスの登録は不要です。</p>
      <label><input title="この接続では利用できません" :disabled="!capabilities.protected" v-model="draft.allowElevated" type="checkbox" />管理者権限のアプリ・UAC画面の共有を許可</label>
      <label><input title="この接続では利用できません" v-model="draft.allowProtectedFiles" type="checkbox" :disabled="!capabilities.protected || (!draft.allowElevated||!draft.fileRoot?.trim())" />管理者画面中も共有フォルダーを転送（soda実行ユーザーの権限）</label>
      <label><input title="この接続では利用できません" v-model="draft.allowProtectedMicrophone" type="checkbox" :disabled="!capabilities.protected || (!draft.allowElevated||!draft.allowMicrophone||!draft.microphoneEndpoint?.trim())" />管理者画面中のマイク転送を個別に許可（通常ユーザー・単独共有）</label>
      <p v-if="draft.allowElevated">接続時にも管理者画面を選び、操作は接続ごとに許可します。</p>
      <label><input title="この接続では利用できません" :disabled="!capabilities.virtual" v-model="draft.allowVirtualDisplay" type="checkbox" />一時的な仮想画面の作成を許可</label>
      <p v-if="draft.allowVirtualDisplay">接続先Windows 11 x64に署名済み仮想画面ドライバーが必要です。</p>

      <label><input title="この接続では利用できません" :disabled="!capabilities.protected" v-model="draft.allowUnlock" type="checkbox" />操舵室サーバー稼働中のロック解除を許可</label>
      <p v-if="draft.allowUnlock">解除操作にはマウス・キーボードの許可も必要です。</p>
      <label
        ><input title="この接続では利用できません" :disabled="!capabilities.resize"
          v-model="draft.allowDisplayResize"
          type="checkbox"
        />ディスプレイ解像度の変更を許可</label
      >
      </template>
      <label><input :disabled="!capabilities.microphone" v-model="draft.allowMicrophone" type="checkbox" />接続元からのマイク転送を許可</label>
      <label>マイク転送先の仮想オーディオ出力ID<input :disabled="!capabilities.microphone" v-model="draft.microphoneEndpoint" type="text" maxlength="512" placeholder="仮想ケーブルの再生側のデバイスID" /></label>
      <p>仮想オーディオケーブルを別途導入し、Windowsは再生デバイスID、Linuxは仮想sink名、macOSは仮想デバイスUIDを指定してください。アプリでは対応する録音側をマイクとして選びます。</p>
      <label><input :disabled="!capabilities.audio" v-model="draft.allowSystemAudio" type="checkbox" />システム音声の送信を許可</label>
      <p>共有するPCの通常デスクトップの音を送ります。接続側でも音声共有と再生を開始してください。</p>
      <label>ファイル共有フォルダ（空欄で無効）<input :disabled="!capabilities.files" v-model="draft.fileRoot" type="text" maxlength="4096" placeholder="このサーバーOSの絶対パス" /></label>
      <p>このフォルダの中だけを送受信します。既存ファイルは上書きしません。WSLサーバーでは/mnt/c等のパスを指定します。</p>
      <button data-assistant-action type="button" @click="save">共有設定を保存</button>
    </fieldset>
    <DesktopEndpointSettings v-if="capabilities.endpoint" :can-configure="state?.canConfigure===true" />
    <p v-if="message" role="status">{{ message }}</p>
  </section>
</template>
<style scoped>
fieldset {
  border: 0;
  padding: 0;
}
label {
  display: block;
  margin-block: 8px;
}
</style>
