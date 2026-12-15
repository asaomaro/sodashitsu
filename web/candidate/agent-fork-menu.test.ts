import { expect, it } from 'vitest';
import type { Pane } from '@sodashitsu/protocol';
import { forkUnavailableReason } from '../adopted/packages/web/src/components/agentFork';
it('allows only a current Muse UUIDv7, without allowing AGY or remote',()=>{
 const id='01991c52-9c00-7000-8000-000000000001';
 const pane={agent:{kind:'muse'},agentSession:{kind:'muse',sessionId:id}} as unknown as Pane;
 expect(forkUnavailableReason(pane,true)).toBeNull();
 expect(forkUnavailableReason({...pane,agentSession:{kind:'muse',sessionId:'f273b50f-f048-4947-81e0-68c86d4f239d'}},true)).toBe('bad_session_id');
 expect(forkUnavailableReason({...pane,agent:{...pane.agent!,kind:'agy'}},true)).toBe('not_claude');
 expect(forkUnavailableReason(pane,false)).toBe('remote');
});

it('allows only a matching non-nil Copilot UUID on the local pane',()=>{
 const id='f273b50f-f048-4947-81e0-68c86d4f239d';
 const pane={agent:{kind:'copilot'},agentSession:{kind:'copilot',sessionId:id}} as unknown as Pane;
 expect(forkUnavailableReason(pane,true)).toBeNull();
 expect(forkUnavailableReason({...pane,agentSession:{kind:'copilot',sessionId:'00000000-0000-0000-0000-000000000000'}},true)).toBe('bad_session_id');
 expect(forkUnavailableReason({...pane,agentSession:{kind:'copilot',sessionId:'bad'}},true)).toBe('bad_session_id');
 expect(forkUnavailableReason({...pane,agentSession:{kind:'muse',sessionId:id}},true)).toBe('no_session_id');
 expect(forkUnavailableReason(pane,false)).toBe('remote');
 expect(forkUnavailableReason({agentSession:{kind:'copilot',sessionId:id}} as unknown as Pane,true)).toBeNull();
 expect(forkUnavailableReason({agentSession:{kind:'agy',sessionId:id}} as unknown as Pane,true)).toBe('not_claude');
});
