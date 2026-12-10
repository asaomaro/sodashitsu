import { expect, it, vi } from 'vitest';
import { NativeChildUsage } from './native-child-usage';
import type { NativeComposition } from './native-composition';
const pane={workspace_id:'w',pane_id:'p',run_id:'r'};
it('closes a late usage selection after the panel is disposed',async()=>{
  let resolve!:(id:string)=>void;
  const close=vi.fn(async()=>{}), open=vi.fn(()=>new Promise<string>(r=>{resolve=r;}));
  const native={childUsageTarget:()=>({pane,before:()=>true,current:()=>true}),onReportedSessionChanged:()=>()=>{},client:{localManagementConnection:()=>()=>true,openChildUsage:open,closeChildTranscript:close}};
  const owner=new NativeChildUsage(native as unknown as NativeComposition,'p','child','revision',1,()=>{},()=>true);
  const pending=owner.refresh();owner.dispose();resolve('usage-selection');await pending;
  expect(close).toHaveBeenCalledWith('usage-selection',expect.any(Function));
});
it('does not replay an open whose outcome is unknown',async()=>{
  const open=vi.fn(async()=>{throw {code:'outcome_unknown'};});
  const native={childUsageTarget:()=>({pane,before:()=>true,current:()=>true}),onReportedSessionChanged:()=>()=>{},client:{localManagementConnection:()=>()=>true,openChildUsage:open,closeChildTranscript:async()=>{}}};
  const owner=new NativeChildUsage(native as unknown as NativeComposition,'p','child','revision',1,()=>{},()=>true);
  await owner.refresh();await owner.refresh();expect(open).toHaveBeenCalledTimes(1);owner.dispose();
});
it('continues a selected child after stop but discards a late result after parent retirement',async()=>{
  let current=true, finish!:(value:any)=>void;
  const read=vi.fn(()=>new Promise(resolve=>{finish=resolve;})), changed=vi.fn(),close=vi.fn(async()=>{});
  const native={childUsageTarget:()=>({pane,before:()=>true,current:()=>current}),onReportedSessionChanged:()=>()=>{},client:{localManagementConnection:()=>()=>true,openChildUsage:async()=>'selection',readChildUsage:read,closeChildTranscript:close}};
  const owner=new NativeChildUsage(native as unknown as NativeComposition,'p','child','revision',1,changed,()=>true);
  const first=owner.refresh();await Promise.resolve();
  finish({result:{status:'ok',usage:{source:'transcript',consumptionScope:'self',partial:true}},running:false});await first;
  expect(changed).toHaveBeenCalledWith(expect.objectContaining({result:expect.objectContaining({status:'ok'})}));
  const second=owner.refresh();current=false;finish({result:{status:'ok'},running:false});await second;
  expect(changed).not.toHaveBeenCalledWith(expect.objectContaining({result:{status:'ok'}}));owner.dispose();
});
it('pauses while collapsed and refreshes the same selection after reopening',async()=>{
  vi.useFakeTimers();
  try {
    let visible=true;
    const open=vi.fn(async()=>'selection'), read=vi.fn(async()=>({result:{status:'unavailable'},running:false}));
    const native={childUsageTarget:()=>({pane,before:()=>true,current:()=>true}),onReportedSessionChanged:()=>()=>{},client:{localManagementConnection:()=>()=>true,openChildUsage:open,readChildUsage:read,closeChildTranscript:async()=>{}}};
    const owner=new NativeChildUsage(native as unknown as NativeComposition,'p','child','revision',1,()=>{},()=>visible);
    owner.start();await vi.advanceTimersByTimeAsync(0);
    expect(open).toHaveBeenCalledTimes(1);expect(read).toHaveBeenCalledTimes(1);
    visible=false;await vi.advanceTimersByTimeAsync(20000);expect(read).toHaveBeenCalledTimes(1);
    visible=true;await owner.refresh();expect(open).toHaveBeenCalledTimes(1);expect(read).toHaveBeenCalledTimes(2);
    owner.dispose();
  } finally { vi.useRealTimers(); }
});
it('opens formal usage as a separate purpose and preserves captured source',async()=>{
  const source={kind:'codex',session_id:'parent',report_revision:'revision'} as const;
  const open=vi.fn(async()=> 'usage-selection'), active=vi.fn(), read=vi.fn(async()=>({result:{status:'unavailable'},running:false}));
  const native={childUsageTarget:vi.fn(()=>({pane,before:()=>true,current:()=>true})),onReportedSessionChanged:()=>()=>{},client:{localManagementConnection:()=>()=>true,openChildHistory:open,openChildUsage:active,readChildUsage:read,closeChildTranscript:async()=>{}}};
  const owner=new NativeChildUsage(native as unknown as NativeComposition,'p','child','revision',1,()=>{},()=>true,{source,entryId:'entry'});
  await owner.refresh();expect(native.childUsageTarget).toHaveBeenCalledWith('p','child','revision',1,source);
  expect(open).toHaveBeenCalledWith('usage',pane,'child','revision','entry',expect.any(Function),expect.any(Function));
  expect(active).not.toHaveBeenCalled();owner.dispose();
});

it('forwards the displayed Grok witness to the initial usage open',async()=>{
 const witness='a'.repeat(64),open=vi.fn(async()=> 'selected');
 const native={childUsageTarget:vi.fn(()=>({pane,before:()=>true,current:()=>true})),onReportedSessionChanged:()=>()=>{},client:{localManagementConnection:()=>()=>true,openChildUsage:open,readChildUsage:async()=>({result:{status:'unavailable'},running:false}),closeChildTranscript:async()=>{}}};
 const owner=new NativeChildUsage(native as unknown as NativeComposition,'p','same','revision',1,()=>{},()=>true,undefined,witness);
 await owner.refresh();
 expect(native.childUsageTarget).toHaveBeenCalledWith('p','same','revision',1,undefined,witness);
 expect(open).toHaveBeenCalledWith(pane,'same','revision',expect.any(Function),expect.any(Function),witness);
 owner.dispose();
});
