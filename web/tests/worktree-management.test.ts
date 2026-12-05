import { describe, expect, it } from 'vitest';
import { ProtocolError } from '../src/protocol';
import { worktreeBody, worktreeReply, worktreeRejection } from '../src/worktree-management';
import { W, C } from './fixtures';

describe('native worktree DTO', () => {
  it('validates the preview target and branch before its revision can be used', () => {
    const request={op:'preview',workspace_id:W,branch:'feature'} as const;
    const response={status:'previewed',workspace_id:W,branch:'feature',path:'/tmp/w',revision:'observed'};
    expect(worktreeReply(response,request)).toMatchObject({revision:'observed'});
    expect(()=>worktreeReply({...response,workspace_id:C},request)).toThrow(ProtocolError);
    expect(()=>worktreeReply({...response,branch:'other'},request)).toThrow(ProtocolError);
    expect(worktreeBody({op:'create',workspace_id:W,branch:'feature',expected_revision:'observed'})).toContain('observed');
  });
  it('preserves definite rejections and does not treat an unknown receipt as rejection', () => {
    expect(worktreeRejection(409,{status:'rejected',code:'branch_in_use'})).toBe('branch_in_use');
    expect(worktreeRejection(503,{status:'outcome_unknown',path:null})).toBeNull();
  });
});
