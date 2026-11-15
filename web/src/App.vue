<script setup lang="ts">
import { computed,nextTick,onBeforeUnmount,onMounted,ref,shallowRef,watch } from 'vue';
import { Client,type Phase } from './client';
import type { Document,PaneStatus,UUID } from './protocol';
import LoginView from './components/LoginView.vue';
import TerminalPane from './components/TerminalPane.vue';
const phase=ref<Phase>('connecting'),state=shallowRef<Document|null>(null),status=shallowRef<PaneStatus|null>(null),selected=ref<UUID|null>(null),notice=ref(''),pending=ref(false),loginBusy=ref(false),title=ref('');
const terminal=ref<InstanceType<typeof TerminalPane>>(),createButton=ref<HTMLButtonElement>(),dialog=ref<HTMLDialogElement>(),cwdInput=ref<HTMLInputElement>(),cancelButton=ref<HTMLButtonElement>();
const modal=ref<'create'|'delete'|'stop'|null>(null),cwd=ref(''),shell=ref('/bin/sh');let opener:HTMLElement|null=null;
const messages:Record<string,string>={clipboard_unavailable:'クリップボードへの書き込みが許可されていません。ブラウザの権限を確認してください。',unauthorized:'認証が失効しました。ログインし直してください。',forbidden:'接続元が許可されていません。',busy:'処理が混み合っています。入力は再送していません。',conflict:'実行状態が変わりました。対象を選び直してください。',outcome_unknown:'操作結果を確認できませんでした。一覧や出力を確認してください。自動では再送していません。',input_discarded:'接続・選択が変わったため未送信の入力を破棄しました。',input_limit:'入力が上限を超えています。分けて貼り付けてください。',protocol_error:'画面の更新を検証できませんでした。再接続してください。',not_running:'この端末は現在入力を受け付けていません。',unavailable:'接続できませんでした。',observation_limit:'端末の表示量が上限に達しました。'};
function show(code:string){notice.value=messages[code]??`操作を完了できませんでした（${code}）。`;}
const client=new Client({phase:value=>{phase.value=value;},state:value=>{state.value=value;},status:value=>{status.value=value;},notice:show,render:async snapshot=>{
  title.value=snapshot.header.metadata.title;await nextTick();await terminal.value?.apply(snapshot);
}});
const workspaces=computed(()=>state.value?.snapshot.workspaces??[]);
const items=computed(()=>workspaces.value.flatMap(w=>w.tabs.flatMap(t=>t.panes.map(p=>({workspace:w,tab:t,pane:p})))));
const current=computed(()=>items.value.find(item=>item.pane.id===selected.value));
const ready=computed(()=>phase.value==='ready');
const running=computed(()=>ready.value&&status.value?.status==='running');
const phaseLabel=computed(()=>({auth_required:'ログインが必要です',connecting:'接続中',ready:'接続済み',reconnecting:'再接続中',protocol_error:'更新エラー',offline:'未接続'})[phase.value]);
const statusLabel=computed(()=>({not_running:'停止中',running:'稼働中',exited:'終了',failed:'起動・入出力エラー'})[status.value?.status??'not_running']);
function focusUI(){if(createButton.value?.offsetParent)createButton.value.focus();else document.getElementById('pane-select')?.focus();}
async function choose(pane:UUID|null){selected.value=pane;title.value='';try{await client.select(pane);await nextTick();terminal.value?.focus();}catch(error){client.report(error);}}
watch(items,values=>{
 if(selected.value&&values.some(i=>i.pane.id===selected.value))return;
 const focus=state.value?.snapshot.focus?.pane_id;const next=values.find(i=>i.pane.id===focus)?.pane.id??values[0]?.pane.id??null;
 void choose(next).then(()=>{if(!next)focusUI();});
});
async function login(token:string){loginBusy.value=true;notice.value='';try{await client.login(token);}catch(error){client.report(error);}finally{loginBusy.value=false;}}
async function logout(){try{await client.logout();}catch(error){client.report(error);}}
function openModal(kind:'create'|'delete'|'stop'){
 if(!ready.value||pending.value)return;opener=document.activeElement as HTMLElement;modal.value=kind;cwd.value='';shell.value='/bin/sh';
 void nextTick().then(()=>{dialog.value?.showModal();if(kind==='create')cwdInput.value?.focus();else cancelButton.value?.focus();});
}
function closeModal(){dialog.value?.close();modal.value=null;cwd.value='';shell.value='/bin/sh';opener?.focus();}
async function confirm(){
 if(!modal.value||pending.value||!ready.value)return;
 const kind=modal.value,workspace=current.value?.workspace.id,pane=selected.value,createCwd=cwd.value,createShell=shell.value;
 pending.value=true;notice.value='';
 // Capture intent now. Closing the dialog does not abandon this accepted operation.
 try{
   if(kind==='create'){const result=await client.create(createCwd,createShell);if(ready.value)await choose(result.pane_id);}
   else if(kind==='delete'&&workspace){await client.remove(workspace);}
   else if(kind==='stop'&&pane){await client.stopPane();}
   closeModal();await nextTick();if(selected.value)terminal.value?.focus();else focusUI();
 }catch(error){client.report(error);}finally{pending.value=false;await nextTick();if(modal.value===null){if(selected.value)terminal.value?.focus();else focusUI();}}
}
async function start(){if(!selected.value||pending.value)return;pending.value=true;try{await client.startPane(selected.value);await nextTick();terminal.value?.focus();}catch(error){client.report(error);}finally{pending.value=false;}}
function input(bytes:Uint8Array){try{client.input(bytes);}catch(error){client.report(error);}}
function resize(cols:number,rows:number,w:number,h:number){void client.resize(cols,rows,w,h).catch(error=>client.report(error));}
onMounted(()=>{void client.start();});onBeforeUnmount(()=>client.dispose());
</script>
<template>
  <LoginView v-if="phase==='auth_required'" :busy="loginBusy" :error="notice" @login="login" />
  <div v-else class="app-shell">
    <header class="app-header"><div class="brand"><span class="brand-mark" aria-hidden="true">舵</span><div><strong>Sodashitsu</strong><small>操舵室</small></div></div><span class="connection" :data-phase="phase" role="status">{{phaseLabel}}</span><button class="quiet" @click="client.start()" :disabled="phase==='connecting'">再接続</button><button class="quiet" @click="logout" :disabled="!ready">ログアウト</button></header>
    <div v-if="notice" class="notice" role="alert"><span>{{notice}}</span><button aria-label="メッセージを閉じる" @click="notice=''">×</button></div>
    <div class="workspace-body">
      <aside class="sidebar"><div class="section-label">ワークスペース</div><button ref="createButton" class="create-workspace" :disabled="!ready||pending" @click="openModal('create')">＋ 新規作成</button>
        <div class="workspace-list"><div v-for="w in workspaces" :key="w.id" class="workspace-group"><h2>{{w.label||w.cwd}}</h2><template v-for="tab in w.tabs" :key="tab.id"><button v-for="pane in tab.panes" :key="pane.id" :aria-current="selected===pane.id?'true':undefined" :disabled="!ready" @click="choose(pane.id)"><span>{{pane.label||tab.label||pane.shell}}</span><small>{{pane.id.slice(0,8)}}</small></button></template></div></div>
      </aside>
      <main class="workspace-main">
        <div class="mobile-picker"><label for="pane-select">ワークスペース・端末</label><select id="pane-select" :value="selected??''" :disabled="!ready" @change="choose(($event.target as HTMLSelectElement).value||null)"><option value="" disabled>端末を選択</option><option v-for="item in items" :key="item.pane.id" :value="item.pane.id">{{item.workspace.label||item.workspace.cwd}} · {{item.pane.label||item.pane.shell}}</option></select><button :disabled="!ready||pending" @click="openModal('create')">＋ 新規</button></div>
        <div v-if="current" class="terminal-toolbar"><div class="terminal-heading"><strong>{{title||current.pane.label||current.pane.shell}}</strong><small>{{current.pane.cwd}} · {{statusLabel}}</small></div><button v-if="status?.status!=='running'" :disabled="!ready||pending||!status" @click="start">起動</button><button v-else :disabled="!ready||pending" @click="openModal('stop')">停止</button><button :disabled="!running" @click="terminal?.fit()">サイズ調整</button><button :disabled="!status?.run_id||!terminal?.ready" @click="terminal?.selectAll()">全選択</button><button class="danger quiet" :disabled="!ready||pending" @click="openModal('delete')">削除</button></div>
        <TerminalPane v-if="status?.run_id&&selected" ref="terminal" :key="selected+status.run_id" :enabled="running" :blocked="modal!==null" @input="input" @resize="resize" @notice="show" @escape-u-i="focusUI" />
        <div v-else class="empty"><span aria-hidden="true" class="empty-mark">⌘</span><h1>{{current?'端末は停止しています':'作業を始める'}}</h1><p>{{current?'起動ボタンで新しい実行を開始できます。':'ワークスペースを作成して、エージェントやシェルを起動できます。'}}</p><button v-if="!current" :disabled="!ready||pending" @click="openModal('create')">ワークスペースを作成</button></div>
        <footer class="terminal-footer"><span>{{pending?'操作の結果を確認中…':current?.pane.id.slice(0,8)??'端末未選択'}}</span><span>Ctrl + Shift + M：画面の操作へ</span></footer>
      </main>
    </div>
    <dialog ref="dialog" :aria-labelledby="modal==='create'?'create-title':'confirm-title'" @cancel.prevent="closeModal" @close="modal=null">
      <form v-if="modal==='create'" @submit.prevent="confirm"><p class="eyebrow">NEW WORKSPACE</p><h2 id="create-title">ワークスペースを作成</h2><label for="cwd">作業フォルダ（絶対パス）</label><input id="cwd" ref="cwdInput" v-model="cwd" placeholder="/home/user/project" required :disabled="pending"><label for="shell">起動するプログラム</label><input id="shell" v-model="shell" required :disabled="pending"><p class="muted">サーバが動作しているマシン上のパスを指定してください。</p><div class="dialog-actions"><button ref="cancelButton" type="button" class="quiet" @click="closeModal">{{pending?'閉じる':'取り消し'}}</button><button type="submit" :disabled="pending||!ready">{{pending?'作成中…':'作成して起動'}}</button></div></form>
      <form v-else @submit.prevent="confirm"><h2 id="confirm-title">{{modal==='delete'?'ワークスペースを削除しますか？':'端末を停止しますか？'}}</h2><p>{{modal==='delete'?'このワークスペースの端末を終了して、一覧から削除します。':'動作中のプログラムを終了します。再度起動すると新しい実行になります。'}}</p><div class="dialog-actions"><button ref="cancelButton" type="button" class="quiet" @click="closeModal">{{pending?'閉じる':'取り消し'}}</button><button class="danger" type="submit" :disabled="pending||!ready">{{modal==='delete'?'削除する':'停止する'}}</button></div></form>
    </dialog>
  </div>
</template>
