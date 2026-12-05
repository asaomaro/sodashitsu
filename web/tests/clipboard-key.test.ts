import { describe, expect, it } from 'vitest';
import { beginClipboardKey, clipboardKeyPress } from '../src/clipboard-image';

describe('clipboard key ownership',()=>{
  it('tracks the actual assigned physical code through repeat and release',()=>{
    const doc=new EventTarget() as unknown as Document,scope=new AbortController(),press=beginClipboardKey(doc,scope.signal,'KeyK');
    const key=(type:string,code:string,repeat=false)=>{const event=new Event(type) as KeyboardEvent;Object.defineProperties(event,{code:{value:code},repeat:{value:repeat}});return event;};
    const repeated=key('keydown','KeyK',true);expect(clipboardKeyPress(doc,repeated)).toBe(press);
    const other=key('keyup','KeyV');doc.dispatchEvent(other);expect(clipboardKeyPress(doc,other)).toBeUndefined();
    const release=key('keyup','KeyK');doc.dispatchEvent(release);expect(clipboardKeyPress(doc,release)).toBe(press);
    expect(press.acceptsRelease()).toBe(false);press.fallback=true;expect(press.acceptsRelease()).toBe(true);
    scope.abort();expect(press.acceptsRelease()).toBe(false);
  });
});
