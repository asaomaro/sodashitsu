<script setup lang="ts">
import { inject, onBeforeUnmount, ref, watch } from "vue";
import { ConnectionKey } from "../injection.js";

interface NetworkSettingsResult {
  permissions: { allowLanHttp: boolean };
  canConfigure: boolean;
}

const props = withDefaults(defineProps<{ active?: boolean }>(), { active: true });
const connection = inject(ConnectionKey);
const state = ref<NetworkSettingsResult>();
const allowLanHttp = ref(false), busy = ref(false), message = ref("");
let generation = 0;
onBeforeUnmount(() => { generation++; });
watch(() => props.active, async active => {
  const current = ++generation;
  state.value = undefined;
  if (!active) return;
  message.value = "";
  try {
    const result = (await connection!.request("network.settings.get" as never, {} as never)) as NetworkSettingsResult;
    if (current !== generation) return;
    state.value = result;
    allowLanHttp.value = result.permissions.allowLanHttp;
  } catch { if (current === generation) message.value = "接続設定を取得できません。"; }
}, { immediate: true });
async function save() {
  if (busy.value || !state.value?.canConfigure) return;
  busy.value = true;
  const current = generation;
  try {
    const result = (await connection!.request("network.settings.set" as never, { allowLanHttp: allowLanHttp.value } as never)) as NetworkSettingsResult;
    if (current !== generation) return;
    state.value = result;
    message.value = "保存しました。待ち受け先を変える場合は --host を指定してサーバーを起動し直してください。既存の接続には再接続時から適用します。";
  } catch { if (current === generation) message.value = "保存できませんでした。このPCのlocalhost画面から設定してください。"; }
  finally { busy.value = false; }
}
</script>
<template>
  <section class="settings-section" aria-labelledby="settings-network">
    <h3 id="settings-network" class="settings-heading">接続</h3>
    <p>プライベートIP（10.x、172.16〜31.x、192.168.x、IPv6 ULA）へのHTTP接続を許可します。認証と操作委譲のコード交換は必要です。</p>
    <p>HTTPでは通信が暗号化されません。ブラウザのクリップボード・音声など、HTTPSが必要な機能は制限されます。</p>
    <p v-if="state && !state.canConfigure">変更は、このPCのlocalhost画面または端末版から行ってください。</p>
    <fieldset :disabled="busy || !state?.canConfigure">
      <label><input v-model="allowLanHttp" type="checkbox" />LAN内のHTTP接続を許可</label>
      <button type="button" @click="save">接続設定を保存</button>
    </fieldset>
    <p v-if="message" role="status">{{ message }}</p>
  </section>
</template>
<style scoped>
fieldset { border: 0; padding: 0; }
label { display: block; margin-block: 8px; }
</style>
