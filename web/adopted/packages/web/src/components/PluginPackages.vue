<script setup lang="ts">
import { inject, onMounted, ref, onBeforeUnmount, watch } from "vue";
import { LOCAL_MACHINE_ID } from "@sodashitsu/client-core";
import type { PackageCandidate } from "../../../../../src/extension-packages";
import { showPath } from "../extensions/approvalView.js";
import { ExtensionControllerKey } from "../injection.js";
import { useViewStore } from "../store/view.js";
import { useExtensionsStore } from "../store/extensions.js";
import { useMachinesStore } from "../store/machines.js";
const controller=inject(ExtensionControllerKey,null), view=useViewStore(), machines=useMachinesStore(), store=useExtensionsStore();
const candidates=ref<PackageCandidate[]>([]), selected=ref<PackageCandidate|null>(null), busy=ref(false), error=ref(""), limited=ref(false), loaded=ref(false), armed=ref(false);
let dead=false, generation=0, timer:ReturnType<typeof setTimeout>|null=null;
const current=()=>!dead && view.dialogContext?.kind==='settings' && machines.selectedId===LOCAL_MACHINE_ID;
function disarm():void { armed.value=false; if(timer)clearTimeout(timer);timer=null; }
function select(candidate:PackageCandidate):void {
  generation++;disarm();selected.value=candidate;
  const g=generation;timer=setTimeout(()=>{if(g===generation && current() && selected.value===candidate)armed.value=true;},1000);
}
function cancel():void {generation++;disarm();selected.value=null;busy.value=false;}
watch(()=>[view.dialogContext,machines.selectedId],()=>{cancel();});
async function refresh():Promise<void> {
  if(busy.value||!controller||!current())return;
  cancel();const owner=generation;busy.value=true;loaded.value=false;error.value="";
  try {const r=await controller.packages(()=>current()&&owner===generation);if(r&&owner===generation){candidates.value=r.candidates;limited.value=r.limited;loaded.value=true;}else if(current()&&owner===generation)error.value="配置されたパッケージを取得できません";}
  finally {if(owner===generation)busy.value=false;}
}
async function register():Promise<void> {
  const candidate=selected.value;if(!candidate||!controller||!armed.value||busy.value||!current())return;
  const g=generation;busy.value=true;error.value="";
  try {
    const result=await controller.installPackage(candidate,()=>current()&&g===generation&&selected.value===candidate&&armed.value);
    if(!current()||g!==generation)return;
    if(result==='done'){cancel();busy.value=false;await refresh();}
    else if(result==='failed'||result==='stale')error.value="登録を完了できませんでした。操作結果を確認してください。";
    else if(result==='unknown')error.value="登録の結果を確認できません。操作結果を確認してください。";
  } finally {if(g===generation)busy.value=false;}
}
onMounted(()=>void refresh());
onBeforeUnmount(()=>{dead=true;cancel();});
</script>
<template>
  <div class="plugin-packages">
    <h4>配置されたプラグインパッケージ</h4>
    <button data-assistant-action :disabled="busy || !current()" @click="refresh">パッケージを探す</button>
    <p role="status" v-if="error">{{ error }}</p>
    <p v-for="[key,id] in store.operationUnknown" :key="id" role="status">操作結果は不明です（操作ID: {{ id }}）。<button type="button" @click="controller?.retryOperation(key,current)">結果を再確認</button></p>
    <p v-if="limited">探索の上限に達したため一部を表示しています。</p>
    <p v-if="loaded && !candidates.length && !error">未登録のパッケージはありません。</p>
    <article v-for="candidate in candidates" :key="candidate.key">
      <strong>{{ showPath(candidate.name) }} {{ candidate.version }}</strong><span> · {{ candidate.target.scope === "user" ? "ユーザー全体" : "PJ限定" }}</span>
      <p>{{ showPath(candidate.path) }}</p>
      <button data-assistant-action :disabled="busy" @click="select(candidate)">確認して登録</button>
    </article>
    <section v-if="selected" class="plugin-package-review" aria-label="パッケージ登録の確認">
      <h4>{{ showPath(selected.name) }} {{ selected.version }} を登録</h4>
      <p>{{ showPath(selected.description) }}</p><p>配置元: {{ showPath(selected.path) }}</p>
      <p>範囲: {{ selected.target.scope === "user" ? "すべてのワークスペース" : showPath(selected.root ?? '') }}</p>
      <p>権限: {{ selected.allow.join("、") || "追加権限なし" }} · {{ selected.files }}ファイル</p>
      <p>OSの利用者の権限でプログラムを起動します。登録時は無効です。</p>
      <p class="package-digest">検証値: {{ selected.digest }}</p>
      <button data-assistant-action :disabled="busy || !armed" @click="register">確認したパッケージを登録</button><button data-assistant-action :disabled="busy" @click="cancel">キャンセル</button>
    </section>
  </div>
</template>
<style scoped>
.plugin-packages article,
.plugin-package-review {
  border: 1px solid var(--soda-menu-border);
  padding: 10px;
  margin: 8px 0;
}
.plugin-packages p {
  overflow-wrap: anywhere;
}
.package-digest {
  font-family: monospace;
  font-size: 0.8em;
}
.plugin-packages button {
  font: inherit;
}
</style>
