import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createPinia } from 'pinia';
import { NotificationController } from '../adopted/packages/web/src/notify/NotificationController';
import { useNotificationsStore } from '../adopted/packages/web/src/store/notifications';
import { useViewStore } from '../adopted/packages/web/src/store/view';
import type { Client } from '../src/client';
import type { Notice } from '../src/notifications';
const id=(n:number)=>`00000000-0000-4000-8000-${String(n).padStart(12,'0')}`;
const row=(n:number):Notice=>({workspace_id:id(1),pane_id:id(n+10),run_id:id(n+20),notice_id:id(n+30),kind:'waiting'});
const flush=async()=>{for(let i=0;i<10;i++)await Promise.resolve();};
describe('adopted native notifications',()=>{
 beforeEach(()=>{vi.useFakeTimers();vi.stubGlobal('window',{addEventListener:vi.fn(),removeEventListener:vi.fn()});vi.stubGlobal('localStorage',{getItem:()=>null,setItem:()=>{}});});
 it('baselines inbox, delays new waits, and preserves an unconfirmed route',async()=>{
  const pinia=createPinia(),first=row(1),second=row(2);let watch='';
  const client={subscribeInbox:vi.fn(async (id:string)=>{watch=id;return {watch_id:id,revision:1n,notices:[first]};}),unsubscribeInbox:vi.fn(async()=>{}),subscribeDecisions:vi.fn(async()=>({revision:0n,notices:[]})),updateDecision:vi.fn(async()=>{throw new Error('unknown');}),localManagementConnection:()=>()=>true};
  const openTarget=vi.fn(async()=>false),desktop={permission:()=> 'default' as const,request:async()=> 'default' as const,show:()=>true,closeByTag:vi.fn()},sound={play:()=> 'played' as const,unlock:async()=>true};
  const ctl=new NotificationController({pinia,client:client as unknown as Client,openTarget,desktop,sound,isPaneVisible:()=>false,hasFocus:()=>true});
  ctl.onOpened();await flush();expect(useNotificationsStore(pinia).queue).toHaveLength(0);
  ctl.onPacket({type:'inbox',snapshot:{watch_id:watch,revision:2n,notices:[first,second]}});await flush();
  await vi.advanceTimersByTimeAsync(1000);await flush();expect(useNotificationsStore(pinia).queue).toHaveLength(1);
  ctl.focusNotification(second.notice_id);await flush();expect(openTarget).toHaveBeenCalledTimes(1);expect(useNotificationsStore(pinia).queue).toHaveLength(1);expect(client.updateDecision).not.toHaveBeenCalled();
  ctl.onClosed();vi.useRealTimers();
 });
 it('cancels a pending desktop popup when the watched source becomes stale',async()=>{
  const pinia=createPinia(),first=row(1),second=row(2);let watch='',source='';
  const client={subscribeInbox:vi.fn(async (id:string)=>{watch=id;return {watch_id:id,revision:1n,notices:[first]};}),unsubscribeInbox:vi.fn(async()=>{}),subscribeDecisions:vi.fn(async()=>({revision:0n,notices:[]})),updateDecision:vi.fn(),localManagementConnection:()=>()=>true,
    watchSummarySource:vi.fn(async (_target:unknown,id:string)=>{source=id;return {}; }),unwatchSummarySource:vi.fn(async()=>{}),readNotificationSummary:vi.fn(()=>new Promise(()=>{}))};
  const desktop={permission:()=> 'granted' as const,request:async()=> 'granted' as const,show:vi.fn(()=>true),closeByTag:vi.fn()},sound={play:()=> 'played' as const,unlock:async()=>true};
  const ctl=new NotificationController({pinia,client:client as unknown as Client,openTarget:async()=>false,desktop,sound,isPaneVisible:()=>false,hasFocus:()=>false});
  useNotificationsStore(pinia).setPrefs({desktop:true});ctl.summarySettings(id(99),true);ctl.onOpened();await flush();
  ctl.onPacket({type:'inbox',snapshot:{watch_id:watch,revision:2n,notices:[first,second]}});await flush();await vi.advanceTimersByTimeAsync(1000);await flush();
  expect(source).not.toBe('');ctl.sourceChanged(source);await vi.advanceTimersByTimeAsync(15000);await flush();expect(desktop.show).not.toHaveBeenCalled();
  ctl.onClosed();vi.useRealTimers();
 });
 it('accepts a known resolved receipt after that live notice disappears',async()=>{
  const pinia=createPinia(),n=row(3);let watch='',finish!:(v:any)=>void;
  const client={subscribeInbox:vi.fn(async(id:string)=>{watch=id;return {watch_id:id,revision:1n,notices:[n]};}),unsubscribeInbox:vi.fn(async()=>{}),subscribeDecisions:vi.fn(async()=>({revision:1n,notices:[{...n,status:'deferred',at:1}]})),updateDecision:vi.fn(()=>new Promise(resolve=>{finish=resolve;})),localManagementConnection:()=>()=>true};
  const desktop={permission:()=> 'default' as const,request:async()=> 'default' as const,show:()=>true,closeByTag:vi.fn()},sound={play:()=> 'played' as const,unlock:async()=>true};
  const ctl=new NotificationController({pinia,client:client as unknown as Client,openTarget:async()=>true,desktop,sound,isPaneVisible:()=>false,hasFocus:()=>true});
  ctl.onOpened();await flush();const result=ctl.focusHistoryEntry(n.notice_id);await flush();
  ctl.onPacket({type:'inbox',snapshot:{watch_id:watch,revision:2n,notices:[]}});await flush();
  finish({revision:2n,record:{...n,status:'resolved',at:2}});expect(await result).toBe(true);
  ctl.onClosed();vi.useRealTimers();
 });
 it('subscribes workspace live notices in remote mode without inbox and resets on machine switch',async()=>{
  const pinia=createPinia(),ws=id(1),done:Notice={workspace_id:ws,pane_id:id(15),run_id:id(25),notice_id:id(35),kind:'completed',occurred_at:1234};
  useViewStore(pinia).setView(ws,id(2));
  let watch='';
  const client={subscribeLive:vi.fn(async (workspace:string,w:string)=>{watch=w;return {workspace_id:workspace,watch_id:w,revision:1n,notices:[]};}),subscribeInbox:vi.fn(),unsubscribeInbox:vi.fn(),subscribeDecisions:vi.fn(async()=>({revision:0n,notices:[]})),updateDecision:vi.fn(),localManagementConnection:()=>()=>false,summaryConnection:()=>()=>true};
  const desktop={permission:()=> 'default' as const,request:async()=> 'default' as const,show:()=>true,closeByTag:vi.fn()},sound={play:()=> 'played' as const,unlock:async()=>true};
  const ctl=new NotificationController({pinia,client:client as unknown as Client,openTarget:async()=>true,desktop,sound,isPaneVisible:()=>false,hasFocus:()=>true});
  ctl.onOpened(true);await flush();
  expect(client.subscribeLive).toHaveBeenCalledTimes(1);expect(client.subscribeInbox).not.toHaveBeenCalled();
  ctl.onPacket({type:'live',snapshot:{workspace_id:ws,watch_id:watch,revision:2n,notices:[done]}});await flush();
  expect(useNotificationsStore(pinia).queue.map(q=>q.key)).toEqual([done.notice_id]);
  ctl.resetForMachineSwitch();await flush();
  expect(useNotificationsStore(pinia).queue).toHaveLength(0);expect(useNotificationsStore(pinia).history).toHaveLength(0);
  vi.useRealTimers();
 });
});
