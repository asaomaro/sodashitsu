import {expect,it} from 'vitest';
import {appCatalogFixture,V,viewDeclarationFixture} from '../tests/app-fixtures';
import {domain,P,R,T} from '../tests/fixtures';
import {displayMetadata} from '../src/displays';
import {nativeViewPlacements} from './native-app-placements';

it('offers placements only for the current bound and authorized view',()=>{
 const catalog=appCatalogFixture(),doc=domain();
 doc.snapshot.workspaces[0]!.tabs[0]!.views.push({id:V,extension_key:'user:app-example',view_id:'details',target:'pane',pane_id:P,placement:'right'});
 const face=displayMetadata({pane_id:P,id:crypto.randomUUID(),version:crypto.randomUUID(),name:V.replaceAll('-',''),owner:{scope:'user',extension_id:'app-example',run_id:R},kind:'panel',format:'text',title:null,size:200,collapsed:false,expires_at_ms:null});
 const get=()=>nativeViewPlacements(catalog,doc,face,T,V);
 expect(get()).toEqual(viewDeclarationFixture().placements);
 expect(nativeViewPlacements(null,doc,face,T,V)).toEqual([]);
 expect(nativeViewPlacements(catalog,doc,face,T,crypto.randomUUID())).toEqual([]);
 const view=catalog.instances.find(v=>v.instance_id===V)!;
 view.active=false;expect(get()).toEqual([]);view.active=true;
 view.run_id=crypto.randomUUID();expect(get()).toEqual([]);view.run_id=R;
 const candidate=catalog.candidates[0]!, declaration=candidate.views[0]!;
 declaration.available=false;expect(get()).toEqual([]);declaration.available=true;
 candidate.selection.run_id=crypto.randomUUID();expect(get()).toEqual([]);candidate.selection.run_id=R;
 doc.snapshot.workspaces[0]!.tabs[0]!.views[0]!.target='tab';
 declaration.declaration.targets=['pane'];expect(get()).toEqual([]);
});
