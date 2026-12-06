import {ordinaryFaces,primaryFace,viewFace} from '../../../../../src/app-views';
import type { NativeComposition } from '../../../../../candidate/native-composition';
import type { DisplayMetadata } from '../../../../../src/displays';
import type { useDisplayStore } from '../store/display.js';
import { useSettingsStore } from '../store/settings.js';
import type { DisplayPreferences } from '../../../../../src/displays';
import { faceInfo } from './faceInfo.js';

export interface DisplayControllerOptions {
  composition:NativeComposition;
  store:ReturnType<typeof useDisplayStore>;
  active:()=>boolean;
  toast(message:string):void;
}
/** Layout is local; the native client owns the subscription, renderer and operations. */
export class DisplayController {
  private panes:string[]=[];
  private preference:DisplayPreferences|null=null;
  private preferenceGeneration=0;
  private sessionGeneration=0;
  private settingsOperations = new Map<string,()=>boolean>();
  get manager(){return this.opts.composition.faceClient;}
  constructor(private readonly opts:DisplayControllerOptions) {
    opts.composition.onFacesChanged(()=>this.sync());
  }
  setPanes(panes:string[]):void {
    this.panes=[...new Set(panes)].slice(0,64);
    this.update();
  }
  private update():void {
    const enabled=this.opts.active();
    if(!enabled){this.opts.composition.faceClient.reset();this.opts.store.clear();return;}
    this.opts.composition.faceClient.view(this.panes,
      {panel:true,band:true,actions:true,script_html:true,collapse:true});
  }
  onOpened():void {this.update();if(this.opts.active())void this.readPreferences(()=>this.opts.active());}
  onClosed():void {this.invalidatePreferences();this.opts.composition.faceClient.reset();this.opts.store.clear();}
  resetForMachineSwitch():void {this.sessionGeneration++;this.settingsOperations.clear();this.manager.operations.resetSession();this.invalidatePreferences();this.opts.composition.faceClient.reset();this.opts.store.clear();}
  /** Retire pending reads and confirmations without hiding the last observed policy. */
  retirePreferenceRead():void {this.preferenceGeneration++;this.preference=null;}
  invalidatePreferences():void {this.retirePreferenceRead();useSettingsStore().setDisplayScriptEnabled(null);}
  async readPreferences(current:()=>boolean):Promise<void> {
    this.retirePreferenceRead();if(!this.opts.active() || !current())return;
    const generation=this.preferenceGeneration, client=this.opts.composition.client, owner=client.localManagementConnection();
    if(!owner())return;
    try {const value=await client.displayPreferences();if(generation===this.preferenceGeneration && owner() && current()) {this.preference=value;useSettingsStore().setDisplayScriptEnabled(value.script_html_enabled);}}
    catch {if(generation===this.preferenceGeneration && current())this.opts.toast('表示設定を確認できませんでした');}
  }
  captureScript():{version:string;generation:number}|null {return this.preference ? {version:this.preference.version,generation:this.preferenceGeneration}:null;}
  setScript(enabled:boolean,expected:{version:string;generation:number},current:()=>boolean):void {
    const value=this.preference, client=this.opts.composition.client,owner=client.localManagementConnection();
    if(!value || value.version!==expected.version || this.preferenceGeneration!==expected.generation || !owner() || !current()){this.opts.toast('設定または接続が変わりました。読み直してください');return;}
    const version=value.version;this.invalidatePreferences();
    const id=crypto.randomUUID(), session=this.sessionGeneration;
    try {this.settingsOperations.set(id,()=>session===this.sessionGeneration && this.opts.active());this.manager.operations.submit(id,{kind:'settings',version,script_html_enabled:enabled});}
    catch {this.settingsOperations.delete(id);this.opts.toast('表示設定を保存できませんでした');return;}
    this.opts.toast('表示設定の保存を要求しました。結果が不明な場合は再読み込みしてください');
  }
  sync():void {
    for(const operation of this.manager.operations.views) {
      const current=this.settingsOperations.get(operation.id);
      if(!current || !current() || operation.sending || operation.reading || operation.needsTracking)continue;
      this.settingsOperations.delete(operation.id);
      if(operation.record?.status==='succeeded') void this.readPreferences(current);
      else this.opts.toast('表示設定の結果を確認してください');
    }
    if(!this.opts.active())return;
    const manager=this.opts.composition.faceClient;
    if(!manager.metadataReady) {
      this.opts.store.replaceAll([...this.opts.store.infos.values()].filter(face=>this.panes.includes(face.paneId)));
      return;
    }
    const doc=this.opts.composition.client.state, catalogue=this.opts.composition.apps.catalog.catalog;
    const allowed=new Map<string,import('../../../../../src/display-client').DisplayView>();
    const mainIds=new Set<string>();
    if(doc)for(const workspace of doc.snapshot.workspaces)for(const tab of workspace.tabs)for(const pane of tab.panes){
      if(!this.panes.includes(pane.id))continue;
      for(const row of ordinaryFaces(catalogue,workspace.id,tab.id,pane,tab.views,manager.views))allowed.set(row.metadata.id,row);
      if(pane.content.kind==='app'){
        for(const narrow of [false,true]){
          const face=primaryFace(catalogue,workspace.id,tab.id,pane,manager.views,narrow,useSettingsStore().displayScriptEnabled===true);
          if(face.entry){allowed.set(face.entry.metadata.id,face.entry);mainIds.add(face.entry.metadata.id);}
        }
      }
      for(const binding of tab.views.filter(v=>v.pane_id===pane.id)){
        const face=viewFace(catalogue,workspace.id,tab.id,binding,manager.views,useSettingsStore().displayScriptEnabled===true);
        if(face.entry)allowed.set(face.entry.metadata.id,face.entry);
      }
    }
    this.opts.store.setMainFaceIds(mainIds);
    this.opts.store.replaceAll([...allowed.values()].map(view=>faceInfo(view.metadata)));
  }
  view(id:string) {return this.opts.composition.faceClient.views.find(view=>view.metadata.id===id) ?? null;}
  ordinary(metadata:DisplayMetadata,collapsed:boolean,visible:boolean):void {
    this.opts.composition.faceClient.ordinary(metadata,collapsed,visible);
  }
  dismiss(selector:{id:string}|{paneId:string}):void {
    const targets=this.opts.composition.faceClient.views.filter(view=>'id' in selector ? view.metadata.id===selector.id : view.metadata.pane_id===selector.paneId);
    for(const target of targets)try {this.opts.composition.faceClient.dismiss(target.metadata);}catch {this.opts.toast('表示を閉じられませんでした');}
  }
}
