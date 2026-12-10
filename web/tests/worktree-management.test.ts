import { describe, expect, it } from 'vitest';
import { ProtocolError } from '../src/protocol';
import { worktreeBody, worktreeReply, worktreeRejection, worktreeUnknown } from '../src/worktree-management';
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
  it('requires remove proof and separates deleted-but-close-unknown from deletion unknown', () => {
    const request={op:'remove',workspace_id:W,path:'/tmp/w',force:false,expected_revision:'evidence'} as const;
    expect(JSON.parse(worktreeBody(request))).toEqual(request);
    expect(worktreeReply({status:'removed',workspace_id:W,closed_workspace_id:C},request)).toEqual({status:'removed',workspace_id:W,closed_workspace_id:C});
    expect(()=>worktreeReply({status:'removed',workspace_id:C,closed_workspace_id:null},request)).toThrow(ProtocolError);
    expect(worktreeUnknown(503,{status:'outcome_unknown',path:'/tmp/w'},request)).toBe('worktree_remove_outcome_unknown');
    expect(worktreeUnknown(503,{status:'removed_close_unknown',path:'/tmp/w'},request)).toBe('worktree_removed_close_unknown');
    expect(worktreeUnknown(503,{status:'removed_close_unknown',path:'/tmp/other'},request)).toBeNull();
  });

});
