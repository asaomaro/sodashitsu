<script setup lang="ts">
import { computed,nextTick,onBeforeUnmount,onMounted,ref,shallowRef,watch } from 'vue';
import { Client,type Phase,OperationError } from './client';
import type { Document,PaneStatus,UUID } from './protocol';
import type { WorkspaceEdit } from './workspace';
import LoginView from './components/LoginView.vue';
import TerminalPane from './components/TerminalPane.vue';
import WorkspaceTabs from './components/WorkspaceTabs.vue';
type Modal='create'|'delete'|'stop'|'add_tab'|'split_right'|'split_down'|'rename_tab'|'rename_pane'|'close_tab'|'close_pane';
interface Target {workspace:UUID;tab:UUID;pane:UUID;name:string;count:number;paneIds:UUID[];lastTab:boolean}
const phase=ref<Phase>('connecting'),state=shallowRef<Document|null>(null),status=shallowRef<PaneStatus|null>(null),selected=ref<UUID|null>(null),notice=ref(''),pending=ref(false),loginBusy=ref(false),title=ref(''),autoFocus=ref(true);
const terminal=ref<InstanceType<typeof TerminalPane>>(),createButton=ref<HTMLButtonElement>(),dialog=ref<HTMLDialogElement>(),cwdInput=ref<HTMLInputElement>(),nameInput=ref<HTMLInputElement>(),cancelButton=ref<HTMLButtonElement>();
const modal=ref<Modal|null>(null),target=ref<Target|null>(null),cwd=ref(''),shell=ref('/bin/sh'),label=ref('');
let opener:HTMLElement|null=null,selectionRevision=0,selectionRequest=0,focusRevision=0,closedFocusRevision=0;
const messages:Record<string,string>={target_changed:'対象の端末が変わりました。更新された内容を確認し、もう一度確定してください。',invalid_input:'入力を確認してください。パス・名前・指定内容が有効ではありません。',not_found:'操作対象がなくなりました。一覧を確認してください。',clipboard_unavailable:'クリップボードへの書き込みが許可されていません。ブラウザの権限を確認してください。',unauthorized:'認証が失効しました。ログインし直してください。',forbidden:'接続元が許可されていません。',busy:'処理が混み合っています。入力は再送していません。',conflict:'実行状態が変わりました。対象を選び直してください。',outcome_unknown:'操作結果を確認できませんでした。一覧や出力を確認してください。自動では再送していません。',input_discarded:'接続・選択が変わったため未送信の入力を破棄しました。',input_limit:'入力が上限を超えています。分けて貼り付けてください。',protocol_error:'画面の更新を検証できませんでした。再接続してください。',not_running:'この端末は現在入力を受け付けていません。',unavailable:'接続できませんでした。',observation_limit:'端末の表示量が上限に達しました。'};
function show(code:string){notice.value=messages[code]??`操作を完了できませんでした（${code}）。`;}
const client=new Client({phase:value=>{phase.value=value;},state:value=>{state.value=value;},status:(pane,value)=>{if(pane===selected.value)status.value=value;},notice:show,render:async snapshot=>{
 title.value=snapshot.header.metadata.title;await nextTick();const view=terminal.value;if(!view)return false;await view.apply(snapshot);return view===terminal.value;
}});
const workspaces=computed(()=>state.value?.snapshot.workspaces??[]);
const items=computed(()=>workspaces.value.flatMap(w=>w.tabs.flatMap(t=>t.panes.map(p=>({workspace:w,tab:t,pane:p})))));
const current=computed(()=>items.value.find(item=>item.pane.id===selected.value));
const ready=computed(()=>phase.value==='ready');
const running=computed(()=>ready.value&&status.value?.status==='running');
const tabIndex=computed(()=>current.value?.workspace.tabs.findIndex(t=>t.id===current.value?.tab.id)??-1);
const phaseLabel=computed(()=>({auth_required:'ログインが必要です',connecting:'接続中',ready:'接続済み',reconnecting:'再接続中',protocol_error:'更新エラー',offline:'未接続'})[phase.value]);
const statusLabel=computed(()=>({not_running:'停止中',running:'稼働中',exited:'終了',failed:'起動・入出力エラー'})[status.value?.status??'not_running']);
const launching=computed(()=>modal.value==='create'||modal.value==='add_tab'||modal.value==='split_right'||modal.value==='split_down');
const renaming=computed(()=>modal.value==='rename_tab'||modal.value==='rename_pane');
const modalTitle=computed(()=>({create:'ワークスペースを作成',delete:'ワークスペースを削除しますか？',stop:'端末を停止しますか？',add_tab:'タブを追加',split_right:'右に端末を分割',split_down:'下に端末を分割',rename_tab:'タブ名を変更',rename_pane:'ペイン名を変更',close_tab:'タブを閉じますか？',close_pane:'ペインを閉じますか？'})[modal.value??'create']);
function usable(element:HTMLElement|null):element is HTMLElement{return !!element?.isConnected&&!!element.getClientRects().length&&!element.matches(':disabled');}
function focusUI(){
 const tab=document.querySelector<HTMLElement>('[role=tab][aria-selected=true]');
 if(usable(createButton.value??null))createButton.value!.focus();else if(usable(tab))tab.focus();else document.querySelector<HTMLElement>('.app-shell button:not(:disabled),.app-shell select:not(:disabled)')?.focus();
}
function restoreOpener(){if(usable(opener))opener.focus();else focusUI();}
async function choose(pane:UUID|null,focusTerminal=true,user=true,recover=true){
 const previous=selected.value;if(user)selectionRevision++;const request=++selectionRequest;autoFocus.value=focusTerminal;selected.value=pane;title.value='';
 try{await client.view(pane?[pane]:[],pane);status.value=pane?client.statuses.get(pane)??null:null;await nextTick();if(focusTerminal&&request===selectionRequest)terminal.value?.focus();}catch(error){
  if(error instanceof OperationError&&error.code==='not_found'&&request===selectionRequest){
   const candidates=items.value.filter(item=>item.pane.id!==pane),next=recover?(candidates.find(item=>item.pane.id===previous)??candidates[0])?.pane.id??null:null;
   await choose(next,focusTerminal,false,false);
  }
  client.report(error);
 }
}
function chooseTab(id:UUID){const tab=current.value?.workspace.tabs.find(t=>t.id===id);if(tab)void choose(tab.focused_pane_id,false);}
watch(items,values=>{
 if(selected.value&&values.some(i=>i.pane.id===selected.value))return;
 const focus=state.value?.snapshot.focus?.pane_id;const next=values.find(i=>i.pane.id===focus)?.pane.id??values[0]?.pane.id??null;
 void choose(next,true,false).then(()=>{if(!next)focusUI();});
});
watch(phase,value=>{if(value==='auth_required'&&modal.value)closeModal(false);});
async function login(token:string){loginBusy.value=true;notice.value='';try{await client.login(token);}catch(error){client.report(error);}finally{loginBusy.value=false;}}
async function logout(){try{await client.logout();}catch(error){client.report(error);}}
function openModal(kind:Modal){
 if(!ready.value||pending.value||kind!=='create'&&!current.value)return;
 opener=document.activeElement as HTMLElement;notice.value='';modal.value=kind;
 const c=current.value;
 target.value=c?{workspace:c.workspace.id,tab:c.tab.id,pane:c.pane.id,name:kind.includes('tab')?(c.tab.label||`タブ ${tabIndex.value+1}`):(c.pane.label||c.pane.shell),count:c.tab.panes.length,paneIds:c.tab.panes.map(p=>p.id),lastTab:c.workspace.tabs.length===1}:null;
 cwd.value=kind==='create'?'':c?.pane.cwd??'';shell.value=kind==='create'?'/bin/sh':c?.pane.shell??'/bin/sh';label.value=kind==='rename_tab'?c?.tab.label??'':c?.pane.label??'';
 void nextTick().then(()=>{dialog.value?.showModal();if(launching.value)cwdInput.value?.focus();else if(renaming.value){nameInput.value?.focus();nameInput.value?.select();}else cancelButton.value?.focus();});
}
function closeModal(restore=true){dialog.value?.close();modal.value=null;cwd.value='';shell.value='/bin/sh';label.value='';if(restore)restoreOpener();closedFocusRevision=focusRevision;}
function dialogClosed(event:Event){if(event.target===dialog.value&&!dialog.value?.open)modal.value=null;}
function currentTarget(t:Target,kind:Modal):boolean{
 if(kind==='delete')return workspaces.value.some(w=>w.id===t.workspace);
 if(kind==='add_tab')return workspaces.value.some(w=>w.id===t.workspace);
 if(kind==='close_tab'||kind==='rename_tab')return items.value.some(i=>i.tab.id===t.tab);
 return items.value.some(i=>i.pane.id===t.pane);
}
function updateCloseTarget(t:Target):boolean {
 const workspace=workspaces.value.find(w=>w.id===t.workspace),tab=workspace?.tabs.find(tab=>tab.id===t.tab);
 if(!workspace||!tab)return false;
 const ids=tab.panes.map(p=>p.id),same=ids.length===t.paneIds.length&&ids.every(id=>t.paneIds.includes(id));
 if(!same&&target.value?.tab===t.tab)target.value={...t,count:ids.length,paneIds:ids,lastTab:workspace.tabs.length===1};
 return same;
}
async function confirm(){
 if(!modal.value||pending.value||!ready.value)return;
 const kind=modal.value,t=target.value,revision=selectionRevision,initialFocus=focusRevision,submittedFrom=document.activeElement as HTMLElement;
 const createCwd=cwd.value,createShell=shell.value,name=label.value;let focusResult:UUID|null=null,focusResultRevision=0,completed=false;
 pending.value=true;notice.value='';
 try{
  if(kind!=='create'&&(!t||!currentTarget(t,kind)))throw new OperationError('not_found');
  if(kind==='close_tab'&&!updateCloseTarget(t!))throw new OperationError('target_changed');
  let pane:UUID|null=null;
  if(kind==='create'){pane=(await client.create(createCwd,createShell)).pane_id;}
  else if(kind==='delete'){await client.remove(t!.workspace);}
  else if(kind==='stop'){if(selected.value!==t!.pane)throw new OperationError('conflict');await client.stopPane(t!.pane);}
  else {
   let edit:WorkspaceEdit;
   switch(kind){
    case 'add_tab':edit={op:'add_tab',workspace_id:t!.workspace,cwd:createCwd,shell:createShell};break;
    case 'split_right':case 'split_down':edit={op:'split_pane',pane_id:t!.pane,direction:kind==='split_right'?'right':'down',ratio:0.5,cwd:createCwd,shell:createShell};break;
    case 'rename_tab':edit={op:'rename_tab',tab_id:t!.tab,label:name};break;
    case 'rename_pane':edit={op:'rename_pane',pane_id:t!.pane,label:name===''?null:name};break;
    case 'close_tab':edit={op:'close_tab',tab_id:t!.tab,expected_pane_ids:[...t!.paneIds]};break;
    case 'close_pane':edit={op:'close_pane',pane_id:t!.pane};break;
   }
   const result=await client.edit(edit);if('pane_id' in result)pane=result.pane_id;
  }
  completed=true;const wasOpen=modal.value===kind;
  if(wasOpen)closeModal(false);
  if(pane&&revision===selectionRevision&&ready.value&&(wasOpen||focusRevision===closedFocusRevision)){autoFocus.value=true;focusResultRevision=focusRevision;if(selected.value!==pane)await choose(pane,true,false);focusResult=pane;}
  else if(!wasOpen)notice.value='操作が完了しました。一覧を更新しました。';
 }catch(error){
  if(kind==='close_tab'&&t&&error instanceof OperationError&&error.code==='conflict'){
   try{await client.refreshState();updateCloseTarget(t);show('target_changed');}catch(refreshError){client.report(refreshError);}
  }else client.report(error);
 }
 finally{
  pending.value=false;await nextTick();
  if(modal.value===kind&&dialog.value?.open&&!dialog.value.contains(document.activeElement)){
   if(usable(submittedFrom)&&dialog.value.contains(submittedFrom))submittedFrom.focus();
   else (launching.value?cwdInput.value:renaming.value?nameInput.value:cancelButton.value)?.focus();
  }
  if(modal.value===null){
   if(focusResult&&selected.value===focusResult&&revision===selectionRevision&&focusRevision===focusResultRevision)terminal.value?.focus();
   else if(completed&&(kind==='close_tab'||kind==='close_pane'||kind==='delete')&&revision===selectionRevision&&ready.value&&focusRevision===closedFocusRevision){if(selected.value)terminal.value?.focus();else focusUI();}
   else if(revision===selectionRevision&&(focusRevision===initialFocus||focusRevision===closedFocusRevision))restoreOpener();
   else if(!selected.value&&document.activeElement===document.body)focusUI();
  }
 }
}
async function moveTab(delta:number){
 const c=current.value;if(!c||!ready.value||pending.value)return;
 const index=tabIndex.value;if(index+delta<0||index+delta>=c.workspace.tabs.length)return;
 const focused=document.activeElement as HTMLElement,revision=selectionRevision,focusBefore=focusRevision;
 const anchor=delta<0?c.workspace.tabs[index-1]!.id:c.workspace.tabs[index+2]?.id??null;
 let moved=false;pending.value=true;notice.value='';try{await client.edit({op:'move_tab',tab_id:c.tab.id,before_id:anchor});moved=true;}catch(error){client.report(error);}finally{pending.value=false;await nextTick();if(revision===selectionRevision&&focusBefore===focusRevision){if(moved)document.getElementById(`tab-${c.tab.id}`)?.focus();else if(usable(focused))focused.focus();}}
}
async function start(){if(!selected.value||pending.value)return;const pane=selected.value,revision=selectionRevision;pending.value=true;try{await client.startPane(pane);}catch(error){client.report(error);}finally{pending.value=false;await nextTick();if(pane===selected.value&&revision===selectionRevision&&ready.value)terminal.value?.focus();}}
function input(bytes:Uint8Array){try{client.input(selected.value!,bytes);}catch(error){client.report(error);}}
function resize(cols:number,rows:number,w:number,h:number){void client.resize(selected.value!,status.value!.run_id!,cols,rows,w,h).catch(error=>client.report(error));}
const focusChanged=(event:FocusEvent)=>{focusRevision++;if(pending.value&&modal.value===null&&!(event.target as HTMLElement)?.closest('.terminal-host'))autoFocus.value=false;};
onMounted(()=>{document.addEventListener('focusin',focusChanged);void client.start();});onBeforeUnmount(()=>{document.removeEventListener('focusin',focusChanged);client.dispose();});
</script>
<template>
  <LoginView v-if="phase==='auth_required'" :busy="loginBusy" :error="notice" @login="login" />
  <div v-else class="app-shell">
    <header class="app-header"><div class="brand"><span class="brand-mark" aria-hidden="true">舵</span><div><strong>Sodashitsu</strong><small>操舵室</small></div></div><span class="connection" :data-phase="phase" role="status">{{phaseLabel}}</span><button class="quiet" @click="client.start()" :disabled="phase==='connecting'">再接続</button><button class="quiet" @click="logout" :disabled="!ready">ログアウト</button></header>
    <div v-if="notice&&!modal" class="notice" role="alert"><span>{{notice}}</span><button aria-label="メッセージを閉じる" @click="notice=''">×</button></div>
    <div class="workspace-body">
      <aside class="sidebar"><div class="section-label">ワークスペース</div><button ref="createButton" class="create-workspace" :disabled="!ready||pending" @click="openModal('create')">＋ 新規作成</button>
        <div class="workspace-list"><div v-for="w in workspaces" :key="w.id" class="workspace-group"><h2>{{w.label||w.cwd}}</h2><template v-for="tab in w.tabs" :key="tab.id"><button v-for="pane in tab.panes" :key="pane.id" :aria-current="selected===pane.id?'true':undefined" :disabled="!ready" @click="choose(pane.id)"><span>{{pane.label||tab.label||pane.shell}}</span><small>{{pane.id.slice(0,8)}}</small></button></template></div></div>
      </aside>
      <main class="workspace-main">
        <div class="mobile-picker"><label for="pane-select">ワークスペース・端末</label><select id="pane-select" :value="selected??''" :disabled="!ready" @change="choose(($event.target as HTMLSelectElement).value||null)"><option value="" disabled>端末を選択</option><option v-for="item in items" :key="item.pane.id" :value="item.pane.id">{{item.workspace.label||item.workspace.cwd}} · {{item.pane.label||item.pane.shell}}</option></select><button :disabled="!ready||pending" @click="openModal('create')">＋ 新規</button></div>
        <WorkspaceTabs v-if="current" :tabs="current.workspace.tabs" :active="current.tab.id" :disabled="!ready" @select="chooseTab" />
        <section :id="current?`panel-${current.tab.id}`:undefined" :role="current?'tabpanel':undefined" :aria-labelledby="current?`tab-${current.tab.id}`:undefined" class="tab-panel">
        <div v-if="current" class="workspace-actions" role="group" aria-label="タブとペインの操作">
          <button :disabled="!ready||pending" @click="openModal('add_tab')">＋ タブ追加</button><button class="quiet" :disabled="!ready||pending" @click="openModal('split_right')">右に分割</button><button class="quiet" :disabled="!ready||pending" @click="openModal('split_down')">下に分割</button>
          <button class="quiet" :disabled="!ready||pending" @click="openModal('rename_tab')">タブ名を変更</button><button class="quiet" :disabled="!ready||pending" @click="openModal('rename_pane')">ペイン名を変更</button>
          <button class="quiet" :disabled="!ready||pending||tabIndex<1" @click="moveTab(-1)">タブを前へ</button><button class="quiet" :disabled="!ready||pending||tabIndex===current.workspace.tabs.length-1" @click="moveTab(1)">タブを後へ</button>
          <button class="danger quiet" :disabled="!ready||pending" @click="openModal('close_pane')">ペインを閉じる</button><button class="danger quiet" :disabled="!ready||pending" @click="openModal('close_tab')">タブを閉じる</button>
          <div class="pane-picker"><label for="tab-pane-select">このタブのペイン（選択して表示）</label><select id="tab-pane-select" :value="selected" :disabled="!ready" @change="choose(($event.target as HTMLSelectElement).value,false)"><option v-for="(pane,index) in current.tab.panes" :key="pane.id" :value="pane.id">{{pane.label||`端末 ${index+1}`}} · {{pane.id.slice(0,8)}}</option></select></div>
        </div>
        <div v-if="current" class="terminal-toolbar"><div class="terminal-heading"><strong>{{title||current.pane.label||current.pane.shell}}</strong><small>{{current.pane.cwd}} · {{statusLabel}}</small></div><button v-if="status?.status!=='running'" :disabled="!ready||pending||!status" @click="start">起動</button><button v-else :disabled="!ready||pending" @click="openModal('stop')">停止</button><button :disabled="!running" @click="terminal?.fit()">サイズ調整</button><button :disabled="!status?.run_id||!terminal?.ready" @click="terminal?.selectAll()">全選択</button><button class="danger quiet" :disabled="!ready||pending" @click="openModal('delete')">削除</button></div>
        <TerminalPane v-if="status?.run_id&&selected" ref="terminal" :key="selected+status.run_id" :enabled="running" :blocked="modal!==null||pending" :auto-focus="autoFocus" @input="input" @resize="resize" @notice="show" @escape-u-i="focusUI" />
        <div v-else class="empty"><span aria-hidden="true" class="empty-mark">⌘</span><h1>{{current?'端末は停止しています':'作業を始める'}}</h1><p>{{current?'起動ボタンで新しい実行を開始できます。':'ワークスペースを作成して、エージェントやシェルを起動できます。'}}</p><button v-if="!current" :disabled="!ready||pending" @click="openModal('create')">ワークスペースを作成</button></div>
        <footer class="terminal-footer"><span>{{pending?'操作の結果を確認中…':current?.pane.id.slice(0,8)??'端末未選択'}}</span><span>Ctrl + Shift + M：画面の操作へ</span></footer>
        </section>
      </main>
    </div>
    <dialog ref="dialog" aria-labelledby="operation-title" @cancel.prevent="closeModal()" @close="dialogClosed">
      <form @submit.prevent="confirm">
        <h2 id="operation-title">{{modalTitle}}</h2>
        <p v-if="notice" class="error" role="alert">{{notice}}</p>
        <template v-if="launching">
          <p v-if="target&&modal!=='create'">対象: {{target.name}} · {{(modal==='add_tab'?target.workspace:target.pane).slice(0,8)}}</p>
          <label for="cwd">作業フォルダ（絶対パス）</label><input id="cwd" ref="cwdInput" v-model="cwd" placeholder="/home/user/project" required :disabled="pending">
          <label for="shell">起動するプログラム</label><input id="shell" v-model="shell" required :disabled="pending"><p class="muted">サーバが動作しているマシン上のパスを指定してください。</p>
        </template>
        <template v-else-if="renaming"><p>対象: {{target?.name}} · {{(modal==='rename_tab'?target?.tab:target?.pane)?.slice(0,8)}}</p><label for="operation-name">新しい名前</label><input id="operation-name" ref="nameInput" v-model="label" :disabled="pending"><p class="muted">空にすると既定の名前を表示します。</p></template>
        <template v-else>
          <p v-if="modal==='delete'">このワークスペースの端末を終了して、一覧から削除します。</p>
          <p v-else-if="modal==='stop'">動作中のプログラムを終了します。再度起動すると新しい実行になります。</p>
          <template v-else><p>対象: {{target?.name}} · {{(modal==='close_tab'?target?.tab:target?.pane)?.slice(0,8)}}</p><p>{{modal==='close_tab'?`このタブの${target?.count}端末を終了し、一覧から削除します。`:'このペインを終了し、一覧から削除します。'}}<span v-if="target?.lastTab&&(modal==='close_tab'||target.count===1)">最後のタブのためワークスペースも閉じます。</span></p></template>
        </template>
        <div class="dialog-actions"><button ref="cancelButton" type="button" class="quiet" @click="closeModal()">{{pending?'閉じる':'取り消し'}}</button><button :class="!launching&&!renaming?'danger':''" type="submit" :disabled="pending||!ready">{{pending?(launching?'作成中…':'処理中…'):launching?'作成して起動':renaming?'名前を保存':modal==='delete'?'削除する':modal==='stop'?'停止する':'終了して閉じる'}}</button></div>
      </form>
    </dialog>
  </div>
</template>
