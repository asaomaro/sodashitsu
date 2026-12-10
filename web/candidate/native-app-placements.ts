import type {AppCatalog,Placement} from '../src/apps';
import type {DisplayMetadata} from '../src/displays';
import type {Document} from '../src/protocol';

/** Only a currently bound view and its current running declaration may move. */
export function nativeViewPlacements(catalog:AppCatalog|null,document:Document|null,face:DisplayMetadata,tabId:string,instanceId:string):readonly Placement[] {
 const owner=face.owner;
 if(!catalog||!document||owner.scope==='pane')return [];
 const workspace=document.snapshot.workspaces.find(w=>w.id===catalog.workspace_id);
 const tab=workspace?.tabs.find(t=>t.id===tabId);
 const binding=tab?.views.find(v=>v.id===instanceId);
 if(!workspace||!tab||!binding || binding.pane_id!==face.pane_id || !tab.panes.some(p=>p.id===face.pane_id) ||
    binding.id.replaceAll('-','')!==face.name)return [];
 const instance=catalog.instances.find(i=>i.instance_id===binding.id && i.workspace_id===workspace.id && i.tab_id===tab.id &&
   i.pane_id===binding.pane_id && i.kind==='view' && i.extension_key===binding.extension_key);
 if(!instance?.active || !instance.run_id || instance.run_id!==owner.run_id || instance.display_name!==face.name || !instance.view ||
    instance.view.id!==binding.view_id || !instance.view.targets.includes(binding.target) || !instance.view.placements.includes(binding.placement))return [];
 const candidate=catalog.candidates.find(c=>c.selection.extension_key===binding.extension_key && c.selection.run_id===instance.run_id &&
   c.extension_id===owner.extension_id && c.scope===owner.scope);
 const declaration=candidate?.views.find(v=>v.available && v.declaration.id===binding.view_id);
 if(!declaration || JSON.stringify(declaration.declaration)!==JSON.stringify(instance.view) ||
    !declaration.declaration.targets.includes(binding.target) || !declaration.declaration.placements.includes(binding.placement))return [];
 return declaration.declaration.placements;
}
