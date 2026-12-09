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
