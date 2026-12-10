import { describe, expect, it } from 'vitest';
import {
  defaultGraphRule, graphLinkConfig, graphLinks, mergeGraphLink, sameGraphLink,
  type GraphLink, type GraphLinkConfig,
} from '../src/graph-links';
import { ProtocolError } from '../src/protocol';

const ids = [1, 2, 3, 4, 5].map(n => `11111111-1111-4111-8111-11111111111${n}`);
const [A, B, C, I, J] = [ids[0]!, ids[1]!, ids[2]!, ids[3]!, ids[4]!];
const trigger = { kind: 'trigger', on: 'done', prompt: '確認', output_lines: 80, when_busy: 'wait' } as const;
const approval = { kind: 'approval', mode: 'notify', output_lines: 40 } as const;
const link: GraphLink = { id: I, from: A, to: B, rule: trigger, limit: 10, paused: false, used:0, user_paused:false, limit_reached:false };
const snapshot = { revision: 6, paused: true, links: [link] };

describe('local graph link wire', () => {
  it('reads exact kinds, UUIDs and a safe integer revision', () => {
    const packet = {
      ...snapshot,
      revision: Number.MAX_SAFE_INTEGER,
      links: [link, { ...link, id: J, rule: approval, paused: true, user_paused:true }],
    };
    expect(graphLinks(packet)).toEqual(packet);
    for (const value of [
      { ...packet, revision: Number.MAX_SAFE_INTEGER + 1 },
      { ...packet, paused: 1 },
      { ...packet, extra: true },
      { ...packet, links: Array.from({ length: 513 }, () => link) },
      { ...packet, links: [{ ...link, id: '00000000-0000-0000-0000-000000000000' }] },
      { ...packet, links: [{ ...link, to: A }] },
      { ...packet, links: [{ ...link, used:101 }] },
      { ...packet, links: [{ ...link, used:10, limit_reached:false }] },
      { ...packet, links: [{ ...link, user_paused:true, paused:false }] },
      { ...packet, links: [link, { ...link, id: J }] },
      { ...packet, links: [link, { ...link, to: C }] },
      { ...packet, links: [
        { ...link, rule: approval }, { ...link, id: J, to: C, rule: approval },
      ] },
    ]) expect(() => graphLinks(value)).toThrow(ProtocolError);
  });

  it('accepts both pause causes and usage beyond a lowered limit', () => {
    expect(graphLinks({...snapshot,links:[{...link,used:11,limit_reached:true,user_paused:true,paused:true}]}).links[0]).toMatchObject({used:11,user_paused:true,limit_reached:true});
  });

  it('checks the same UTF-8 prompt, White_Space and numeric boundaries as the Rust document', () => {
    expect(graphLinkConfig({ limit: 100, rule: { ...trigger, prompt: '"'.repeat(8192), output_lines: 500 } }))
      .toMatchObject({ limit: 100 });
    expect(graphLinkConfig({ limit: 1, rule: { ...trigger, prompt: '\uFEFF', output_lines: null } }))
      .toMatchObject({ limit: 1 });
    for (const rule of [
      { ...trigger, prompt: 'あ'.repeat(2731) },
      { ...trigger, prompt: '\u0085{output}\u0085', output_lines: null },
      { ...trigger, prompt: '\uD800' },
      { ...trigger, output_lines: 501 },
      { ...approval, output_lines: 0 },
      { kind: 'supervise', output_lines: 1 },
    ]) {
      expect(() => graphLinkConfig({ limit: 10, rule })).toThrow(ProtocolError);
    }
    for (const limit of [0, 1.5, '10', 101]) {
      expect(() => graphLinkConfig({ limit, rule: trigger })).toThrow(ProtocolError);
    }
  });

  it('uses the source form defaults for all three kinds', () => {
    expect(defaultGraphRule('trigger')).toMatchObject({ on: 'done', output_lines: 80, when_busy: 'wait' });
    expect(defaultGraphRule('trigger')).toMatchObject({ prompt: expect.stringContaining('{output}') });
    expect(defaultGraphRule('supervise')).toEqual({ kind: 'supervise' });
    expect(defaultGraphRule('approval')).toEqual(approval);
  });
});

describe('independent editor settings', () => {
  const base: GraphLinkConfig = { rule: trigger, limit: 10 };

  it('keeps a concurrent edit to another field and reports the latest competing value', () => {
    const draft: GraphLinkConfig = { rule: { ...trigger, prompt: '下書き' }, limit: 10 };
    const changed: GraphLinkConfig = { rule: trigger, limit: 48 };
    expect(mergeGraphLink(base, draft, changed)).toEqual({
      kind: 'edit', config: { rule: { ...trigger, prompt: '下書き' }, limit: 48 },
    });
    const competing: GraphLinkConfig = { rule: { ...trigger, prompt: '別画面' }, limit: 10 };
    expect(mergeGraphLink(base, draft, competing)).toEqual({
      kind: 'conflict', fields: [{ field: 'prompt', latest: '別画面' }],
    });
    expect(mergeGraphLink(base, draft, draft)).toEqual({ kind: 'unchanged' });
    expect(mergeGraphLink(base, base, changed)).toEqual({ kind: 'unchanged' });
    expect(mergeGraphLink(base, draft, { rule: approval, limit: 10 })).toMatchObject({ kind: 'conflict' });
  });

  it('does not allow a stale deletion to erase either a pause or a config change', () => {
    expect(sameGraphLink(link, { ...link, rule: { ...trigger } })).toBe(true);
    expect(sameGraphLink(link, { ...link, paused: true })).toBe(false);
    expect(sameGraphLink(link, { ...link, rule: { ...trigger, output_lines: null } })).toBe(false);
    expect(sameGraphLink(link, { ...link, to: C })).toBe(false);
  });

  it('rejects a merged trigger with no text or output in both directions', () => {
    const prompt: GraphLinkConfig = { rule: { ...trigger, prompt: '{output}' }, limit: 10 };
    const lines: GraphLinkConfig = { rule: { ...trigger, output_lines: null }, limit: 10 };
    expect(graphLinkConfig(prompt)).toEqual(prompt);
    expect(graphLinkConfig(lines)).toEqual(lines);
    expect(mergeGraphLink(base, prompt, lines)).toEqual({
      kind: 'conflict', fields: [{ field: 'prompt', latest: trigger.prompt }, { field: 'output_lines', latest: null }],
    });
    expect(mergeGraphLink(base, lines, prompt)).toEqual({
      kind: 'conflict', fields: [{ field: 'prompt', latest: '{output}' }, { field: 'output_lines', latest: 80 }],
    });
  });
});
