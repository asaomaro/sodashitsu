import {expect,it} from 'vitest';
import {primaryFace,viewFace,ordinaryFaces} from '../src/app-views';
import type {DisplayView} from '../src/display-client';
import type {Pane,ViewBinding} from '../src/protocol';
import {appCatalogFixture,appKeyFixture,I,V} from './app-fixtures';
import {P,R,W,T,C} from './fixtures';
const pane:Pane={id:P,label:null,content:{kind:'app',binding:{id:I,extension_key:appKeyFixture}}};
const binding:ViewBinding={id:V,extension_key:appKeyFixture,view_id:'details',target:'tab',pane_id:P,placement:'right'};
const row=(name='sdk-app'):DisplayView=>({instance:C,metadata:{pane_id:P,id:C,version:C,name,owner:{run_id:R,extension_id:'app-example',scope:'user'},kind:'panel',format:'html',title:'Example',size:320,collapsed:false,expires_at_ms:null},collapsed:false,phase:'ready',error:null,retryable:false});
it('selects only the current run, exact anchor and chosen mobile name',()=>{
 const desktop=row(),mobile=row('sdk-mobile'),foreign={...row(),metadata:{...row().metadata,owner:{...row().metadata.owner,run_id:C}}};
 expect(primaryFace(appCatalogFixture(),W,T,pane,[foreign,desktop,mobile],false,true).entry).toBe(desktop);
 expect(primaryFace(appCatalogFixture(),W,T,pane,[desktop,mobile],true,true).entry).toBe(mobile);
 expect(primaryFace(appCatalogFixture(),W,T,pane,[foreign],false,true).entry).toBeNull();
 const wrong={...row(),metadata:{...row().metadata,pane_id:C}};expect(primaryFace(appCatalogFixture(),W,T,pane,[wrong],false,true).entry).toBeNull();
});
it('fails closed for absent, wrong binding/workspace/tab and inactive catalog',()=>{
 for(const catalog of [null,{...appCatalogFixture(),workspace_id:C},{...appCatalogFixture(),instances:[]},{...appCatalogFixture(),instances:appCatalogFixture().instances.map(i=>({...i,active:false,reason:'project_required'}))}])expect(primaryFace(catalog,W,T,pane,[row()],false,true).entry).toBeNull();
 expect(primaryFace(appCatalogFixture(),W,C,pane,[row()],false,true).entry).toBeNull();
 expect(primaryFace(appCatalogFixture(),W,T,{...pane,content:{kind:'app',binding:{id:V,extension_key:appKeyFixture}}},[row()],false,true).entry).toBeNull();
});
it('refuses ambiguous, wrong kind and disallowed script resources without an attach',()=>{
 expect(primaryFace(appCatalogFixture(),W,T,pane,[row(),row()],false,true).entry).toBeNull();
 expect(primaryFace(appCatalogFixture(),W,T,pane,[{...row(),metadata:{...row().metadata,kind:'band'}}],false,true).entry).toBeNull();
 const script={...row(),metadata:{...row().metadata,format:'script-html' as const}};
 expect(primaryFace(appCatalogFixture(),W,T,pane,[script],false,false).reason).toContain('許可');expect(primaryFace(appCatalogFixture(),W,T,pane,[script],false,true).entry).toBe(script);
});
it('projects seven current view placements from persisted binding and UUID32 names',()=>{
 for(const placement of ['left','right','top','bottom','float','band-top','band-bottom'] as const){const face=row(V.replaceAll('-',''));if(placement.startsWith('band-'))face.metadata.kind='band';expect(viewFace(appCatalogFixture(),W,T,{...binding,placement},[face],true).entry).toBe(face);}
 expect(viewFace(appCatalogFixture(),W,T,{...binding,view_id:'other'},[row(V.replaceAll('-',''))],true).entry).toBeNull();
 expect(viewFace(appCatalogFixture(),W,T,binding,[row('details')],true).entry).toBeNull();
});
it('reserves selected and unselected app names and view names without hiding ordinary terminal faces',()=>{
 const rows=[row(),row('sdk-mobile'),row(V.replaceAll('-','')),row('ordinary')];
 expect(ordinaryFaces(appCatalogFixture(),W,T,pane,[binding],rows)).toEqual([rows[3]]);
 expect(ordinaryFaces(null,W,T,pane,[binding],rows)).toEqual([]);
 const terminal:Pane={...pane,content:{kind:'terminal',cwd:'/fixture',shell:'/bin/sh'}};
 expect(ordinaryFaces(null,W,T,terminal,[binding],rows)).toEqual([rows[0],rows[1],rows[3]]);
});
