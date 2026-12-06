import {createPinia,setActivePinia} from 'pinia';
import {beforeEach,expect,it,vi} from 'vitest';
import {useViewerTabsStore} from '../adopted/packages/web/src/store/viewerTabs';
import {useViewStore} from '../adopted/packages/web/src/store/view';
import type {ViewerCatalogPort} from './web-preferences';
import type {ViewerTabPreference} from '../src/web-preferences';
const workspace='20000000-0000-4000-8000-000000000001';
const id=(n:number)=>`10000000-0000-4000-8000-${n.toString(16).padStart(12,'0')}`;
const row=(n:number):ViewerTabPreference=>({id:id(n),machineId:'local',workspaceId:workspace,kind:'web-preview',label:'test'});
beforeEach(()=>setActivePinia(createPinia()));
it('waits for a confirmed catalogue before selecting a new viewer and trims the label',async()=>{
 const view=useViewStore();view.workspaceId=workspace;const store=useViewerTabsStore();let listener!:(rows:ViewerTabPreference[]|null)=>void,finish!:(rows:ViewerTabPreference[])=>void;
 let desired:ViewerTabPreference[]=[];
 const port:ViewerCatalogPort={observe(fn){listener=fn;fn([]);return ()=>{};},refresh(){},mutate(change){desired=change([]);return new Promise(resolve=>{finish=resolve;});}};
 store.bindCatalog(port);const creating=store.create({machineId:'local',workspaceId:workspace,kind:'web-preview',label:'  hello  '});
 expect(store.tabs).toEqual([]);expect(store.active).toBeUndefined();expect(desired[0]?.label).toBe('hello');
 listener(desired);finish(desired);const tab=await creating;expect(store.active?.id).toBe(tab.id);
});
it('does not select a late create after the user changes selection or the root owner is retired',async()=>{
 const view=useViewStore();view.workspaceId=workspace;const store=useViewerTabsStore();let finish!:(rows:ViewerTabPreference[])=>void,desired:ViewerTabPreference[]=[];
 const port:ViewerCatalogPort={observe(fn){fn([row(2)]);return ()=>{};},refresh(){},mutate(change){desired=change([row(2)]);return new Promise(resolve=>{finish=resolve;});}};
 store.bindCatalog(port);store.select(id(2));const creating=store.create({machineId:'local',workspaceId:workspace,kind:'web-preview',label:'new'});
 store.select(null);finish(desired);await creating;expect(store.active).toBeUndefined();
 const next=store.create({machineId:'local',workspaceId:workspace,kind:'web-preview',label:'later'});store.bindCatalog(undefined);finish(desired);
 await expect(next).rejects.toThrow('outcome unknown');expect(store.tabs).toEqual([]);
});
it('moves only current rows in the same real workspace and retains full catalogue order',async()=>{
 const store=useViewerTabsStore();let rows=[row(1),row(2),{...row(3),workspaceId:id(20)}];
 const port:ViewerCatalogPort={observe(fn){fn(rows);return ()=>{};},refresh(){},async mutate(change){rows=change(rows);return rows;}};
 store.bindCatalog(port);await store.move(id(1),id(2));expect(rows.map(x=>x.id)).toEqual([id(2),id(1),id(3)]);
 await expect(store.move(id(1),id(3))).rejects.toThrow('viewer target changed');
});

it('retains confirmed rows while root observation is unavailable and clears them on login retirement',()=>{
 const store=useViewerTabsStore();let listener!:(rows:ViewerTabPreference[]|null)=>void;
 const port:ViewerCatalogPort={observe(fn){listener=fn;fn([row(1)]);return ()=>{};},refresh(){},async mutate(change){return change([]);}};
 store.bindCatalog(port);expect(store.available).toBe(true);listener(null);
 expect(store.available).toBe(false);expect(store.tabs.map(x=>x.id)).toEqual([id(1)]);
 store.bindCatalog(undefined);expect(store.available).toBe(false);expect(store.tabs).toEqual([]);
});

it('retires a captured focus context after selection, workspace, availability or login changes',()=>{
 const view=useViewStore();view.workspaceId=workspace;const store=useViewerTabsStore();let listener!:(rows:ViewerTabPreference[]|null)=>void;
 const port:ViewerCatalogPort={observe(fn){listener=fn;fn([row(1)]);return ()=>{};},refresh(){},async mutate(change){return change([row(1)]);}};
 store.bindCatalog(port);store.select(id(1));const selection=store.captureContext();expect(selection()).toBe(true);
 store.select(null);store.select(id(1));expect(selection()).toBe(false);
 const scope=store.captureContext(),originalScope=store.captureScope();view.workspaceId=id(20);expect(scope()).toBe(false);view.workspaceId=workspace;expect(scope()).toBe(false);expect(originalScope()).toBe(false);
 const disconnected=store.captureContext();listener(null);expect(disconnected()).toBe(false);
 listener([row(1)]);const login=store.captureContext();store.bindCatalog(undefined);expect(login()).toBe(false);
});

it('persists a confirmed VSCode viewer without changing another catalogue row',async()=>{
 const view=useViewStore();view.workspaceId=workspace;const store=useViewerTabsStore();let rows=[{...row(1),kind:'desktop' as const}];
 const port:ViewerCatalogPort={observe(fn){fn(rows);return ()=>{};},refresh(){},async mutate(change){rows=change(rows) as typeof rows;return rows;}};
 store.bindCatalog(port);const created=await store.create({machineId:'local',workspaceId:workspace,kind:'vscode',label:'VSCode'});
 expect(created.kind).toBe('vscode');expect(rows).toHaveLength(2);expect(rows[0]?.kind).toBe('desktop');
});
