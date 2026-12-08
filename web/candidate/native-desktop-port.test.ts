import {afterEach,beforeEach,expect,it,vi} from 'vitest';
beforeEach(()=>vi.stubGlobal('location',{href:'http://localhost:5173/'}));
afterEach(()=>vi.unstubAllGlobals());
import type {Client} from '../src/client';
import {createNativeDesktopPort} from './native-desktop-port';
const scope='20000000-0000-4000-8000-000000000001',physical='20000000-0000-4000-8000-000000000002',machine='20000000-0000-4000-8000-000000000003';
const settings={revision:null,policy:{enabled:false,allowInput:false,allowClipboard:false},canConfigure:true,supported:true,nativePlatform:'linux-portal'} as const;
const client=(get=vi.fn(async()=>settings),set=vi.fn(async()=>settings))=>({getDesktopSettings:get,setDesktopSettings:set} as unknown as Client);
it('uses the checked desktop channel and synchronously retires its lease',()=>{
 let alive=true,selected=machine;const close=vi.fn(),socket=vi.fn((_url:string,_protocol:string)=>({close} as unknown as WebSocket));
 const port=createNativeDesktopPort({selected:()=>selected,root:()=>({client:client(),current:()=>true}),remote:()=>({machine_id:machine,scope_id:scope,connection_id:physical,current:()=>alive}),socket});
 const lease=port.open(machine);expect(new URL(socket.mock.calls[0]![0]).pathname).toBe(`/api/v1/machine-channels/${scope}/desktop/${physical}`);expect(socket.mock.calls[0]![1]).toBe('soda.v1');
 lease.release();expect(lease.current()).toBe(false);lease.release();expect(close).toHaveBeenCalledOnce();
 const old=port.open(machine);alive=false;port.refresh();expect(old.current()).toBe(false);selected='local';expect(()=>port.open(machine)).toThrow();
});
it('retires local paint before issuing a policy write and does not replay it',async()=>{
 const close=vi.fn(),send=vi.fn(async()=>settings),owner=client(vi.fn(async()=>settings),send);
 const port=createNativeDesktopPort({selected:()=> 'local',root:()=>({client:owner,current:()=>true}),remote:()=>undefined,socket:()=>({close} as unknown as WebSocket)});
 await port.getSettings();const lease=port.open('local');
 send.mockImplementation(async()=>{expect(lease.current()).toBe(false);return settings;});
 await port.setSettings(null,{enabled:true,allowInput:true,allowClipboard:false});expect(send).toHaveBeenCalledOnce();expect(close).toHaveBeenCalledOnce();
});
it('never permits settings updates while a remote machine is selected',async()=>{
 const send=vi.fn(async()=>settings),owner=client(vi.fn(async()=>settings),send);
 const port=createNativeDesktopPort({selected:()=>machine,root:()=>({client:owner,current:()=>true}),remote:()=>undefined});
 await expect(port.setSettings(null,{enabled:true,allowInput:true,allowClipboard:false})).rejects.toThrow();expect(send).not.toHaveBeenCalled();
});
