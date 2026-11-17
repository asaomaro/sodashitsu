/** Project current binding/catalog references onto existing DisplayClient resources. */
import type {AppCatalog,AppInstance,Placement} from './apps';
import type {DisplayView} from './display-client';
import type {Pane,UUID,ViewBinding} from './protocol';
export interface AppFace {title:string;entry:DisplayView|null;reason:string|null}
const reasons:Record<string,string>={project_required:'プロジェクトフォルダを設定してください。',declaration_missing:'拡張がアプリの宣言を提供していません。',target_not_supported:'この表示先には対応していません。',placement_not_supported:'この配置には対応していません。',not_running_or_out_of_scope:'拡張が停止中、または現在の対象外です。'};
function current(catalog:AppCatalog|null,workspace:UUID,tab:UUID,pane:UUID,id:UUID,key:string,kind:'main'|'view'):AppInstance|null{
 if(catalog?.workspace_id!==workspace)return null;
 return catalog.instances.find(i=>i.instance_id===id&&i.workspace_id===workspace&&i.tab_id===tab&&i.pane_id===pane&&i.extension_key===key&&i.kind===kind)??null;
}
function face(instance:AppInstance|null,title:string,name:string|null,kind:'panel'|'band',rows:readonly DisplayView[],scriptEnabled:boolean):AppFace{
 if(!instance)return {title,entry:null,reason:'現在のアプリ情報を確認しています。'};
 if(!instance.active||!instance.run_id)return {title,entry:null,reason:reasons[instance.reason??'']??'現在このアプリを利用できません。'};
 const matches=rows.filter(row=>row.metadata.pane_id===instance.pane_id&&row.metadata.owner.run_id===instance.run_id&&row.metadata.name===name);
 if(!matches.length)return {title,entry:null,reason:'拡張からの表示を待っています。'};
 if(matches.length!==1||matches[0]!.metadata.kind!==kind)return {title,entry:null,reason:'表示の種類または識別子が一致しません。'};
 const entry=matches[0]!;
 if(entry.metadata.format==='script-html'&&!scriptEnabled)return {title,entry:null,reason:'スクリプト表示は現在許可されていません。'};
 return {title,entry,reason:null};
}
export function primaryFace(catalog:AppCatalog|null,workspace:UUID,tab:UUID,pane:Pane,rows:readonly DisplayView[],narrow:boolean,scriptEnabled:boolean):AppFace{
 if(pane.content.kind!=='app')return {title:'アプリ',entry:null,reason:'アプリのペインではありません。'};
 const binding=pane.content.binding,instance=current(catalog,workspace,tab,pane.id,binding.id,binding.extension_key,'main');
 const main=instance?.main,name=narrow&&main?.mobile_display?main.mobile_display:main?.display??null;
 return face(instance,main?.title??pane.label??'アプリ',name,'panel',rows,scriptEnabled);
}
export function viewFace(catalog:AppCatalog|null,workspace:UUID,tab:UUID,binding:ViewBinding,rows:readonly DisplayView[],scriptEnabled:boolean):AppFace{
 let instance=current(catalog,workspace,tab,binding.pane_id,binding.id,binding.extension_key,'view');
 if(instance?.view?.id!==binding.view_id||!instance?.view?.targets.includes(binding.target)||!instance?.view?.placements.includes(binding.placement))instance=null;
 return face(instance,instance?.view?.title??'追加ビュー',binding.id.replaceAll('-',''),bandPlacement(binding.placement)?'band':'panel',rows,scriptEnabled);
}
export const bandPlacement=(placement:Placement):boolean=>placement==='band-top'||placement==='band-bottom';
/** Reserved app names are never also mounted as generic display surfaces. */
export function ordinaryFaces(catalog:AppCatalog|null,workspace:UUID,tab:UUID,pane:Pane,bindings:readonly ViewBinding[],rows:readonly DisplayView[]):DisplayView[]{
 let main:AppInstance|null=null;
 if(pane.content.kind==='app'){
  main=current(catalog,workspace,tab,pane.id,pane.content.binding.id,pane.content.binding.extension_key,'main');
  if(!main?.active||!main.run_id||!main.main)return [];
 }
 const viewNames=new Set(bindings.filter(b=>b.pane_id===pane.id).map(b=>b.id.replaceAll('-','')));
 const primaryNames=new Set([main?.main?.display,main?.main?.mobile_display,main?.main?.terminal_display].filter((s):s is string=>!!s));
 return rows.filter(row=>row.metadata.pane_id===pane.id&&!viewNames.has(row.metadata.name)&&!(row.metadata.owner.run_id===main?.run_id&&primaryNames.has(row.metadata.name)));
}
