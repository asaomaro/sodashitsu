import {afterEach,beforeEach,expect,it,vi} from 'vitest';
beforeEach(()=>vi.stubGlobal('location',{href:'http://localhost:5173/'}));
afterEach(()=>vi.unstubAllGlobals());
import {createNativeCdpPort} from './native-cdp-port';
const scope='20000000-0000-4000-8000-000000000001',physical='20000000-0000-4000-8000-000000000002',machine='20000000-0000-4000-8000-000000000003';
it('opens only the dedicated checked lane and synchronously fences retired owners',()=>{
 let live=true,selected=machine;const close=vi.fn(),socket=vi.fn((_url:string,_protocol:string)=>({close} as unknown as WebSocket));
 const port=createNativeCdpPort({selected:()=>selected,root:()=>({current:()=>true}),remote:()=>({machine_id:machine,scope_id:scope,connection_id:physical,current:()=>live}),socket});
 const first=port.open(machine);expect(new URL(socket.mock.calls[0]![0]).pathname).toBe(`/api/v1/machine-channels/${scope}/cdp/${physical}`);expect(socket.mock.calls[0]![1]).toBe('soda.v1');
 first.release();expect(first.current()).toBe(false);first.release();expect(close).toHaveBeenCalledOnce();
 const next=port.open(machine);live=false;port.refresh();expect(next.current()).toBe(false);selected='local';expect(()=>port.open(machine)).toThrow();
 const local=port.open('local');expect(new URL(socket.mock.calls.at(-1)![0]).pathname).toBe('/api/v1/cdp-view');port.refresh(true);expect(local.current()).toBe(false);
});
