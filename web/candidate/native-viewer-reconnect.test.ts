import {createPinia,setActivePinia} from 'pinia';
import {expect,it} from 'vitest';
import type {SessionSnapshot} from '@sodashitsu/protocol';
import {StoreAdapter} from '../adopted/packages/web/src/store/StoreAdapter';
import {useViewStore} from '../adopted/packages/web/src/store/view';
import {useViewerTabsStore} from '../adopted/packages/web/src/store/viewerTabs';
import type {ViewerCatalogPort} from './web-preferences';

it('keeps a viewer selected through snapshot reconnect but a work-tab selection still clears it',()=>{
 const pinia=createPinia();setActivePinia(pinia);
 const w='20000000-0000-4000-8000-000000000001',t='20000000-0000-4000-8000-000000000002';
 const p='20000000-0000-4000-8000-000000000003',id='20000000-0000-4000-8000-000000000004';
 const snapshot={protocol:1,serverVersion:'test',host:null,limits:null,groups:[],
  workspaces:[{id:w,tabIds:[t],activeTabId:t}],
  tabs:[{id:t,workspaceId:w,focusedPaneId:p,layout:{type:'pane',paneId:p}}],
  panes:[{id:p,tabId:t}],focus:{workspaceId:w,tabId:t,paneId:p}} as unknown as SessionSnapshot;
 const view=useViewStore(pinia),viewer=useViewerTabsStore(pinia);
 const rows=[{id,machineId:'local',workspaceId:w,kind:'web-preview' as const,label:'preview'}];
 const port:ViewerCatalogPort={observe(fn){fn(rows);return ()=>{};},refresh(){},async mutate(change){return change(rows);}};
 viewer.bindCatalog(port);
 const adapter=new StoreAdapter({pinia,onAuthRequired(){},onConnectionState(){}});
 adapter.applySnapshot(snapshot,'first');viewer.select(id);expect(viewer.active?.id).toBe(id);
 adapter.applySnapshot(snapshot,'reconnected');expect(viewer.active?.id).toBe(id);
 view.setView(w,t);expect(viewer.active).toBeUndefined();
 viewer.select(id);viewer.bindCatalog(undefined);expect(viewer.active).toBeUndefined();
});
