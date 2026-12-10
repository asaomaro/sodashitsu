import { expect, it, vi } from 'vitest';
import type { Client } from '../src/client';
import type { Notice } from '../src/notifications';
import { notificationZoomFor, notificationZoomRetainsFocus, openNativeNotification } from './native-notification-open';

const notice = {workspace_id:'11111111-1111-4111-8111-111111111111',pane_id:'22222222-2222-4222-8222-222222222222',run_id:'33333333-3333-4333-8333-333333333333',notice_id:'44444444-4444-4444-8444-444444444444',kind:'waiting'} as Notice;
function fixture() {
  let current = true;
  const release=vi.fn(), promote=vi.fn(()=>true), commit=vi.fn(()=>true), finish=vi.fn(), rollback=vi.fn(), render=vi.fn(async()=>true);
  const client={prepareNotification:vi.fn(async()=>({promote,release})),confirmNotification:vi.fn(async()=>true)} as unknown as Client;
  const hooks={current:()=>current,committed:()=>current,rollbackAllowed:()=>current,commit,finish,rollback,painted:()=>true,render};
  return {client,hooks,release,promote,commit,finish,rollback,retire:()=>{current=false;}};
}
it('confirms before promotion and releases the exact target after a successful paint', async()=>{
  const f=fixture();expect(await openNativeNotification(f.client,notice,f.hooks)).toBe(true);
  expect(f.client.confirmNotification).toHaveBeenCalledOnce();expect(f.promote).toHaveBeenCalledOnce();
  expect(f.commit).toHaveBeenCalledOnce();expect(f.finish).toHaveBeenCalledOnce();expect(f.release).toHaveBeenCalledOnce();expect(f.rollback).not.toHaveBeenCalled();
});
it('does not commit or focus a target after user ownership changes during confirmation', async()=>{
  const f=fixture();let resolve!:(value:boolean)=>void;
  vi.mocked(f.client.confirmNotification).mockReturnValue(new Promise(yes=>{resolve=yes;}));
  const work=openNativeNotification(f.client,notice,f.hooks);
  await vi.waitFor(()=>expect(f.client.confirmNotification).toHaveBeenCalledOnce());
  f.retire();resolve(true);expect(await work).toBe(false);
  expect(f.promote).not.toHaveBeenCalled();expect(f.commit).not.toHaveBeenCalled();expect(f.finish).not.toHaveBeenCalled();expect(f.release).toHaveBeenCalledOnce();expect(f.rollback).not.toHaveBeenCalled();
});

it('uses the local notification zoom only while the exact shared tab and connection match',()=>{
  const tab={id:'t',workspaceId:'w',zoomedPaneId:'old'};
  const override={connection:'c',workspace:'w',tab:'t',pane:'target',originalPane:'old',shared:'old'};
  expect(notificationZoomFor(tab,override,'c')).toBe('target');
  expect(notificationZoomFor({...tab,zoomedPaneId:'new'},override,'c')).toBe('new');
  expect(notificationZoomFor(tab,override,'other')).toBe('old');
  expect(notificationZoomFor({...tab,id:'other'},override,'c')).toBe('old');
  expect(notificationZoomRetainsFocus(override, 'old', true)).toBe(true);
  expect(notificationZoomRetainsFocus(override, 'old', false)).toBe(false);
  expect(notificationZoomRetainsFocus(override, 'target', false)).toBe(true);
  expect(notificationZoomRetainsFocus(override, 'another', true)).toBe(false);
});
