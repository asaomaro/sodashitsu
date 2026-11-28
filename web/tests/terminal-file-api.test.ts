import { describe, expect, it } from 'vitest';
import { parseAction, parseInfo, parsePrepared, parseResolve, parseTerminalError, validateCandidates } from '../src/terminal-file-api';
const id = 'a1234567-1234-4234-8234-123456789abc';
const rev = 'a'.repeat(64);
describe('terminal file bounded protocol', () => {
  it('checks shape, identity, revision, size, and result order', () => {
    expect(parseInfo('{"auto":"unknown","opener":false,"download":true}').auto).toBe('remote');
    expect(parseResolve(JSON.stringify({results:[{kind:'file',path:'/a',revision:rev,size:257*1024*1024}]}),1)[0].kind).toBe('file');
    expect(() => parseResolve(JSON.stringify({results:[{kind:'file',path:'/a',revision:'bad',size:1}]}),1)).toThrow();
    expect(() => parseResolve('{"results":[],"results":[]}',0)).toThrow();
    expect(() => parsePrepared(JSON.stringify({action_id:id,kind:'directory',expires_in_ms:30000}),'file')).toThrow();
    expect(() => parseAction(JSON.stringify({action_id:id,state:'sent',code:null,transport:null}), 'b1234567-1234-4234-8234-123456789abc',false)).toThrow();
    expect(() => parseAction(JSON.stringify({action_id:id,state:'sent',code:null}),id,true)).toThrow();
    const transport = {action_id:id,state:'sent',code:null,transport:{state:'sent',code:null}};
    expect(() => parseAction(JSON.stringify(transport),id,false)).toThrow();
    expect(parseAction(JSON.stringify(transport),id,false,true)).toMatchObject(transport);
    expect(() => parseResolve(JSON.stringify({results:Array(4).fill({kind:'directory',path:'/'+ 'a'.repeat(3100),revision:rev})}),4)).toThrow();
    expect(() => validateCandidates(Array.from({length:9}, () => ({kind:'path' as const,value:'a'})))).toThrow();
  });
  it('distinguishes fixed target errors from arbitrary machine failures', () => {
    expect(parseTerminalError(503,'{"error":{"code":"open_unavailable"}}')?.code).toBe('open_unavailable');
    expect(parseTerminalError(503,'{"error":{"code":"machine_unavailable"}}')).toBeNull();
    expect(parseTerminalError(409,'{"error":{"code":"changed","code":"changed"}}')).toBeNull();
  });
});
