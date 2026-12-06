import {createPinia,setActivePinia} from 'pinia';
import {afterEach,beforeEach,expect,it,vi} from 'vitest';
import {useDisplayStore} from '../adopted/packages/web/src/store/display';
import {useSessionStore} from '../adopted/packages/web/src/store/session';
import {faceInfo} from '../adopted/packages/web/src/display/faceInfo';
import {displayMetadata} from '../src/displays';
import {P,R,T} from '../tests/fixtures';
import {V} from '../tests/app-fixtures';

beforeEach(()=>vi.stubGlobal('window',{addEventListener:vi.fn()}));
afterEach(()=>vi.unstubAllGlobals());
it('fails closed for an unknown registered view and moves only to a current allowed placement',()=>{
 setActivePinia(createPinia());const store=useDisplayStore(),session=useSessionStore();
 session.panes.set(P,{id:P,tabId:T} as never);
 session.tabs.set(T,{id:T,views:[{id:V,extensionKey:'user:app-example',viewId:'details',display:V.replaceAll('-',''),paneId:P,target:'pane',placement:'right'}]} as never);
 const face=faceInfo(displayMetadata({pane_id:P,id:crypto.randomUUID(),version:crypto.randomUUID(),name:V.replaceAll('-',''),owner:{scope:'user',extension_id:'app-example',run_id:R},kind:'panel',format:'text',title:null,size:200,collapsed:false,expires_at_ms:null}));
 const move=vi.fn(async()=>{});store.setViewMover(move);
 expect(store.allowedPlacementsOf(face)).toEqual([]);store.setFaceDock(face,'left');expect(move).not.toHaveBeenCalled();
 store.setViewPlacements(()=>['right','left']);
 expect(store.allowedPlacementsOf(face)).toEqual(['right','left']);store.setFaceDock(face,'left');
 expect(move).toHaveBeenCalledWith({tabId:T,viewInstanceId:V,placement:'left'});
 store.setViewPlacements(()=>[]);store.setFaceDock(face,'right');expect(move).toHaveBeenCalledTimes(1);
});
