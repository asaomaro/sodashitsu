import {ref,type Ref} from 'vue';
import {uuid} from '../src/protocol';
export interface CdpRemote {machine_id:string;scope_id:string;connection_id:string;current:()=>boolean}
export interface CdpLease {socket:WebSocket;current:()=>boolean;release:()=>void}
export interface NativeCdpPort {readonly stamp:Ref<number>;available(machine:string):boolean;open(machine:string):CdpLease;refresh(force?:boolean):void}
export function createNativeCdpPort(opts:{selected:()=>string;root:()=>{current:()=>boolean}|undefined;remote:()=>CdpRemote|undefined;socket?:(url:string,protocol:string)=>WebSocket}):NativeCdpPort {
 const stamp=ref(0),leases=new Set<CdpLease>();let generation=0;
 const capture=(machine:string)=>{
  const root=opts.root();if(!root||opts.selected()!==machine)return;
  const remote=machine==='local'?undefined:opts.remote();if(machine!=='local'&&(!remote||remote.machine_id!==machine))return;
  const epoch=generation,current=()=>epoch===generation&&opts.selected()===machine&&root.current()&&(!remote||remote.current());
  return current()?{remote,current}:undefined;
 };
 return {stamp,available:machine=>!!capture(machine),open(machine){
  const owner=capture(machine);if(!owner)throw Error('cdp_unavailable');
  const path=owner.remote?`/api/v1/machine-channels/${uuid(owner.remote.scope_id)}/cdp/${uuid(owner.remote.connection_id)}`:'/api/v1/cdp-view';
  const url=new URL(path,location.href);url.protocol=url.protocol==='https:'?'wss:':'ws:';
  const socket=(opts.socket??((url,protocol)=>new WebSocket(url,protocol)))(url.href,'soda.v1');let closed=false;
  const lease:CdpLease={socket,current:()=>!closed&&owner.current(),release(){if(closed)return;closed=true;leases.delete(lease);socket.close(1000,'cdp viewer retired');}};
  leases.add(lease);return lease;
 },refresh(force=false){if(force)generation++;for(const lease of [...leases])if(!lease.current())lease.release();stamp.value++;}};
}
