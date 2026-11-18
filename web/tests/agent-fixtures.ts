import {W,P,R} from './fixtures';
import type {AgentSnapshot,AgentTarget} from '../src/agent-observation';
export const A='66666666-6666-4666-8666-666666666666',OTHER='77777777-7777-4777-8777-777777777777';
export const agentTargetFixture=():AgentTarget=>({workspace_id:W,pane_id:P,run_id:R});
export const agentSnapshotFixture=(at=1000):AgentSnapshot=>({version:1,...agentTargetFixture(),observed_at:at,expires_at:at+5000,status:'observed',agent:{id:A,kind:'codex',state:'idle',evidence:'screen_idle'}});
