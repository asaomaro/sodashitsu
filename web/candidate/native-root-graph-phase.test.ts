import {expect,it,vi} from 'vitest';
import {rootGraphPhase} from './native-root-graph-phase';
it('only opens a root graph watch for a visible graph while a remote machine is selected',()=>{
 const port={startGraph:vi.fn(),stopGraph:vi.fn()},retire=vi.fn(),load=vi.fn();
 rootGraphPhase(true,false,true,true,port,retire,load);
 rootGraphPhase(true,true,false,true,port,retire,load);
 rootGraphPhase(true,true,true,false,port,retire,load);
 expect(port.startGraph).not.toHaveBeenCalled();expect(load).not.toHaveBeenCalled();
 rootGraphPhase(true,true,true,true,port,retire,load);
 expect(port.startGraph).toHaveBeenCalledOnce();expect(load).toHaveBeenCalledOnce();
});
it('retires remote graph data when the root monitor loses its current connection',()=>{
 const port={startGraph:vi.fn(),stopGraph:vi.fn()},retire=vi.fn(),load=vi.fn();
 rootGraphPhase(false,true,true,true,port,retire,load);expect(port.stopGraph).toHaveBeenCalledOnce();expect(retire).toHaveBeenCalledOnce();expect(load).not.toHaveBeenCalled();
 rootGraphPhase(false,false,true,true,port,retire,load);expect(port.stopGraph).toHaveBeenCalledTimes(2);expect(retire).toHaveBeenCalledOnce();
});
