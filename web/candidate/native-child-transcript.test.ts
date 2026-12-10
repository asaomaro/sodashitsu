import { expect, it, vi } from 'vitest';
import { NativeChildTranscript } from './native-child-transcript';
import type { NativeComposition } from './native-composition';
const pane={workspace_id:'w',pane_id:'p',run_id:'r'};
it('closes a selection accepted after its window was closed',async()=>{
  let resolve!: (value:string)=>void;
  const open=vi.fn(()=>new Promise<string>(r=>{resolve=r;})), close=vi.fn(async()=>{});
  const native={childTranscriptTarget:()=>({pane,before:()=>true,current:()=>true}),client:{localManagementConnection:()=>()=>true,openChildTranscript:open,closeChildTranscript:close}};
  const reader=new NativeChildTranscript(native as unknown as NativeComposition,'p','child','revision');
  const pending=reader.open(); reader.close(); resolve('selection');
  expect(await pending).toBe(false); expect(close).toHaveBeenCalledWith('selection',expect.any(Function));
});
it('keeps an accepted selection readable after child membership changes',async()=>{
  let active=true; const read=vi.fn(async()=>({status:'pending'}));
  const native={childTranscriptTarget:()=>({pane,before:()=>active,current:()=>true}),client:{localManagementConnection:()=>()=>true,openChildTranscript:async()=> 'selection',readChildTranscript:read,closeChildTranscript:async()=>{}}};
  const reader=new NativeChildTranscript(native as unknown as NativeComposition,'p','child','revision');
  expect(await reader.open()).toBe(true); active=false; await reader.read(null);
  expect(read).toHaveBeenCalledTimes(1); reader.close();
});
it('retries a definite busy admission and reads the accepted selection',async()=>{
  vi.useFakeTimers();
  try {
    const open=vi.fn().mockRejectedValueOnce({code:'busy'}).mockResolvedValueOnce('selection');
    const read=vi.fn(async()=>({status:'pending'}));
    const native={childTranscriptTarget:()=>({pane,before:()=>true,current:()=>true}),client:{localManagementConnection:()=>()=>true,openChildTranscript:open,readChildTranscript:read,closeChildTranscript:async()=>{}}};
    const reader=new NativeChildTranscript(native as unknown as NativeComposition,'p','child','revision');
    const pending=reader.open(); await vi.advanceTimersByTimeAsync(150);
    expect(await pending).toBe(true); await reader.read(null);
    expect(open).toHaveBeenCalledTimes(2); expect(read).toHaveBeenCalledTimes(1); reader.close();
  } finally { vi.useRealTimers(); }
});
it('does not retry an admission after the window closes during a busy wait',async()=>{
  vi.useFakeTimers();
  try {
    const open=vi.fn().mockRejectedValue({code:'capacity'});
    const native={childTranscriptTarget:()=>({pane,before:()=>true,current:()=>true}),client:{localManagementConnection:()=>()=>true,openChildTranscript:open,closeChildTranscript:async()=>{}}};
    const reader=new NativeChildTranscript(native as unknown as NativeComposition,'p','child','revision');
    const pending=reader.open(); await Promise.resolve(); reader.close(); await vi.advanceTimersByTimeAsync(150);
    expect(await pending).toBe(false); expect(open).toHaveBeenCalledTimes(1);
  } finally { vi.useRealTimers(); }
});
it('tries again on the next poll after a full round of definite busy replies',async()=>{
  vi.useFakeTimers();
  try {
    const open=vi.fn();
    for(let i=0;i<5;i++) open.mockRejectedValueOnce({code:'busy'});
    open.mockResolvedValueOnce('selection');
    const read=vi.fn(async()=>({status:'pending'}));
    const native={childTranscriptTarget:()=>({pane,before:()=>true,current:()=>true}),client:{localManagementConnection:()=>()=>true,openChildTranscript:open,readChildTranscript:read,closeChildTranscript:async()=>{}}};
    const reader=new NativeChildTranscript(native as unknown as NativeComposition,'p','child','revision');
    const first=reader.open().catch(error=>error);
    await vi.advanceTimersByTimeAsync(600);
    expect(await first).toEqual({code:'busy'}); expect(open).toHaveBeenCalledTimes(5);
    await reader.read(null);
    expect(open).toHaveBeenCalledTimes(6); expect(read).toHaveBeenCalledTimes(1); reader.close();
  } finally { vi.useRealTimers(); }
});
it('opens a formal entry with its captured source instead of the active path',async()=>{
  const source={kind:'codex',session_id:'parent',report_revision:'revision'} as const;
  const opened=vi.fn(async()=> 'selection'), active=vi.fn();
  const native={childTranscriptTarget:vi.fn(()=>({pane,before:()=>true,current:()=>true})),client:{localManagementConnection:()=>()=>true,openChildHistory:opened,openChildTranscript:active,closeChildTranscript:async()=>{}}};
  const reader=new NativeChildTranscript(native as unknown as NativeComposition,'p','child','revision',{source,entryId:'entry'});
  expect(await reader.open()).toBe(true);
  expect(native.childTranscriptTarget).toHaveBeenCalledWith('p','child','revision',source);
  expect(opened).toHaveBeenCalledWith('transcript',pane,'child','revision','entry',expect.any(Function),expect.any(Function));
  expect(active).not.toHaveBeenCalled();reader.close();
});
