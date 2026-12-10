import {describe,expect,it} from 'vitest';
import {externalDisplayLink} from '../src/display-frame/link';
describe('display link validation',()=>{
 it('canonicalizes absolute http(s), rejects credentials and leaves malformed URLs unavailable',()=>{
  expect(externalDisplayLink('HTTPS://EXAMPLE.test/界')).toBe('https://example.test/%E7%95%8C');
  for(const value of ['https://user@example.test/','http://user:pass@example.test/','javascript:alert(1)','/relative','https://','https://example.test/'+ 'a'.repeat(2049)])expect(externalDisplayLink(value)).toBeNull();
 });
});
