import { describe, expect, it } from 'vitest';
import { decodeIntegrationStatus, decodeMutation, projectStatus } from '../src/native-statusline';

describe('native integration status', () => {
  const raw = {agents:{claude:{cli:'detected',hook:'installed'},codex:{cli:'unknown',hook:'unknown'},copilot:{cli:'not_detected',hook:'not_installed'},agy:{cli:'detected',hook:'installed'},muse:{cli:'unknown',hook:'not_installed'},grok:{cli:'unknown',hook:'not_installed'},cursor:{cli:'unknown',hook:'not_installed'}},status_line:'none'};
  it('retains unknown and unavailable settings without inventing booleans', () => {
    const result = projectStatus(decodeIntegrationStatus(raw));
    expect(result.agents.claude.installed).toBe(true);
    expect(result.agents.codex.installed).toBeNull();
    expect(result.agents.codex.cliDetected).toBeNull();
    expect(result.agents.agy.installed).toBe(true);
    expect(result.mutableHooks).toEqual(['claude','codex','copilot','agy','muse','grok','cursor']);
    expect(result.agents.muse.installed).toBe(false);
    expect(result.agents.grok.installed).toBe(false);
    expect(result.agents.cursor.cliDetected).toBeNull();
    expect(result.autoResumeEnabled).toBeNull();
    expect(result.hooksMutable).toBe(false);
    expect(result.statusLine.state).toBe('none');
  });
  it('rejects missing/extra fields and unknown mutation outcomes', () => {
    expect(() => decodeIntegrationStatus({...raw,extra:true})).toThrow();
    const {agy: _agy, ...withoutAgy} = raw.agents;
    expect(() => decodeIntegrationStatus({...raw,agents:withoutAgy})).toThrow();
    expect(() => decodeIntegrationStatus({agents:raw.agents})).toThrow();
    expect(() => decodeMutation({outcome:'done'})).toThrow();
    expect(decodeMutation({outcome:'outcome_unknown'})).toBe('outcome_unknown');
  });
});
