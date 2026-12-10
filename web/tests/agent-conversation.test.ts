import { describe, expect, it } from 'vitest';
import { conversationCursor, conversationIdentity, conversationPage, conversationRequest } from '../src/agent-conversation';
const target = { workspace_id: '00000000-0000-4000-8000-000000000001', pane_id: '00000000-0000-4000-8000-000000000002', run_id: '00000000-0000-4000-8000-000000000003' };
const source = { kind: 'codex', session_id: 'session-1' } as const;
const cursor = { offset: 100, revision: 'a'.repeat(64) };
const end = { offset: 200, revision: 'b'.repeat(64) };
const page = () => ({ ...source, messages: [{ id: 'codex:session-1:100', role: 'user', text: 'hello', at: '2026-12-05' }], end, next: end, partial: false });
describe('current conversation pages', () => {
  it('omits the first cursor and keeps the exact next cursor and source', () => {
    expect(conversationRequest(target, source)).not.toHaveProperty('cursor');
    expect(conversationRequest(target, source, cursor).cursor).toEqual(cursor);
    expect(conversationPage(page(), source, cursor)).toEqual(page());
    const id = 'F273b50F-f048-4947-81e0-68c86D4f239d';
    expect(conversationIdentity({kind:'copilot',session_id:id}).session_id).toBe(id);
    expect(() => conversationIdentity({kind:'copilot',session_id:'session-1'})).toThrow();
  });
  it('rejects changed source, invalid cursor and incorrect continuation', () => {
    expect(() => conversationPage({...page(), session_id:'another'}, source, cursor)).toThrow();
    expect(() => conversationCursor({offset:2 ** 31 + 1,revision:'a'.repeat(64)})).toThrow();
    expect(conversationCursor({offset:2 ** 31,revision:'a'.repeat(64)}).offset).toBe(2 ** 31);
    expect(() => conversationCursor({offset:0,revision:'A'.repeat(64)})).toThrow();
    expect(() => conversationRequest(target, source, null as never)).toThrow();
    expect(() => conversationPage({...page(),next:{...end,revision:'c'.repeat(64)}}, source, cursor)).toThrow();
    expect(() => conversationPage({...page(),end:{...cursor,revision:'c'.repeat(64)},next:null,messages:[]}, source, cursor)).toThrow();
    expect(() => conversationPage({...page(),end:{...end,offset:99},next:null,messages:[]}, source, cursor)).toThrow();
    expect(conversationPage({...page(),end:cursor,next:null,messages:[]}, source, cursor).end).toEqual(cursor);
  });
  it('rejects malformed messages, excess data and unrecognized fields', () => {
    for (const msg of [
      {id:'other:session-1:100',role:'user',text:'ok'},
      {id:'codex:session-1:0100',role:'user',text:'ok'},
      {id:'codex:session-1:200',role:'user',text:'ok'},
      {id:'codex:session-1:100',role:'system',text:'ok'},
      {id:'codex:session-1:100',role:'user',text:'a'.repeat(8193)},
      {id:'codex:session-1:100',role:'user',text:'ok',at:null},
      {id:'codex:session-1:100',role:'user',text:'ok',extra:1},
    ]) expect(() => conversationPage({...page(),messages:[msg]}, source, cursor)).toThrow();
    expect(() => conversationPage({...page(),messages:Array(101).fill(page().messages[0])}, source, cursor)).toThrow();
    expect(() => conversationPage({...page(),extra:true}, source, cursor)).toThrow();
    const large = Array.from({length: 100}, (_, i) => ({id:`codex:session-1:${100+i}`,role:'user',text:'漢'.repeat(8192)}));
    expect(() => conversationPage({...page(),messages:large}, source, cursor)).toThrow();
  });
});

it('validates AGY identity for current conversation',()=>{const id='f273b50f-f048-4947-81e0-68c86d4f239d';expect(conversationIdentity({kind:'agy',session_id:id})).toEqual({kind:'agy',session_id:id});expect(()=>conversationIdentity({kind:'agy',session_id:'bad'})).toThrow();expect(()=>conversationIdentity({kind:'agy',session_id:'00000000-0000-0000-0000-000000000000'})).toThrow();});

it('validates Muse UUIDv7 current conversation identity',()=>{const id='0194a84a-2940-7af2-8c9c-b12c8b7a1234';expect(conversationIdentity({kind:'muse',session_id:id}).session_id).toBe(id);for(const bad of ['00000000-0000-0000-0000-000000000000','f273b50f-f048-4947-81e0-68c86d4f239d','bad'])expect(()=>conversationIdentity({kind:'muse',session_id:bad})).toThrow();});
