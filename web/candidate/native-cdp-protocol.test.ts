import {expect,it} from 'vitest';
import {CdpFrameUrls,CdpServerMessage,jpegBytes} from './native-cdp-protocol';
const base={type:'status',connected:false,title:'',allowInput:false,allowFit:false,control:false,launcherAvailable:false,launcherBusy:false,launchPending:false,devices:[]};
it('accepts only the implemented status and rejects unsupported or malformed metadata',()=>{
 expect(CdpServerMessage.parse(base)).toEqual(base);
 expect(CdpServerMessage.parse({...base,launcherAvailable:true})).toEqual({...base,launcherAvailable:true});
 expect(CdpServerMessage.parse({type:'launchTargets',targets:[{id:'T1',title:'VSCode'}]})).toEqual({type:'launchTargets',targets:[{id:'T1',title:'VSCode'}]});
 expect(()=>CdpServerMessage.parse({...base,extra:true})).toThrow();
 expect(()=>CdpServerMessage.parse({...base,devices:[{id:'bad',title:'x',online:true,busy:false}]})).toThrow();
});
it('checks bounded encoded JPEG and source framing before browser decode',()=>{
 const frame={type:'frame',seq:1,width:800,height:600,data:'/9j/2Q=='};
 expect(CdpServerMessage.parse(frame)).toEqual(frame);expect([...jpegBytes(frame.data)].slice(0,3)).toEqual([255,216,255]);
 expect(()=>jpegBytes('aGVsbG8=')).toThrow();expect(()=>jpegBytes('x')).toThrow();
 expect(()=>CdpServerMessage.parse({...frame,seq:0})).toThrow();expect(()=>CdpServerMessage.parse({...frame,data:'A'.repeat(3*1024*1024+4)})).toThrow();
});

it('revokes blob URLs exactly once on normal completion and owner retirement',()=>{
 const dropped:string[]=[],urls=new CdpFrameUrls(()=>`blob:${dropped.length}`,url=>dropped.push(url));
 const first=urls.create('/9j/2Q==');urls.revoke(first);urls.revoke(first);expect(dropped).toEqual([first]);
 const late=urls.create('/9j/2Q==');urls.clear();urls.revoke(late);expect(dropped).toEqual([first,late]);
});
