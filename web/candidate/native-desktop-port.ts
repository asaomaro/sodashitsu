import {ref,type Ref} from 'vue';
import {uuid,type UUID} from '../src/protocol';
import {OperationError,type Client} from '../src/client';
import type {DesktopSettings,DesktopPolicy} from '../src/desktop-settings';
export type {DesktopSettings,DesktopPolicy} from '../src/desktop-settings';
export interface DesktopRemote {machine_id:string;scope_id:string;connection_id:string;current:()=>boolean}
export interface DesktopLease {socket:WebSocket;current:()=>boolean;release:()=>void}
export interface NativeDesktopPort {
 readonly stamp:Ref<number>;
 available(machine:string):boolean;
 open(machine:string):DesktopLease;
 getSettings():Promise<DesktopSettings>;
 setSettings(revision:UUID|null,policy:DesktopPolicy):Promise<DesktopSettings>;
 refresh(force?:boolean):void;
}
/** The checked owner is supplied by existing root and machine-switch owners. */
export function createNativeDesktopPort(opts:{selected:()=>string;root:()=>{client:Client;current:()=>boolean}|undefined;
 remote:()=>DesktopRemote|undefined;
 socket?:(url:string,protocol:string)=>WebSocket}):NativeDesktopPort {
 const stamp=ref(0),leases=new Set<DesktopLease>();let generation=0,localSupported=false;
 const capture=(machine:string)=>{
  const root=opts.root();if(!root||machine!==opts.selected())return;
  const remote=machine==='local'?undefined:opts.remote();if(machine!=='local'&&(!remote||remote.machine_id!==machine))return;
  if(machine==='local'&&!localSupported)return;
  const epoch=generation,current=()=>generation===epoch&&opts.selected()===machine&&root.current()&&(!remote||remote.current());
  return current()?{remote,current}:undefined;
 };
 async function settings(method:'GET'|'POST',revision?:UUID|null,policy?:DesktopPolicy):Promise<DesktopSettings> {
  let root=opts.root();if(!root||opts.selected()!=='local'||!root.current())throw new OperationError('stale_connection');
  if(method==='POST'){
   if(revision!==null)uuid(revision);
   if(!policy || typeof policy.enabled!=='boolean'||typeof policy.allowInput!=='boolean'||typeof policy.allowClipboard!=='boolean'||(policy.allowAudio!==undefined&&typeof policy.allowAudio!=='boolean')||Object.keys(policy).some(k=>k!=='enabled'&&k!=='allowInput'&&k!=='allowClipboard'&&k!=='allowAudio'))throw new OperationError('invalid_input');
   generation++;for(const lease of [...leases])lease.release();stamp.value++;
   root=opts.root();if(!root||opts.selected()!=='local'||!root.current())throw new OperationError('stale_connection');
  }
  const epoch=generation,current=()=>generation===epoch&&opts.selected()==='local'&&root!.current();
  const result=method==='GET'?await root.client.getDesktopSettings():await root.client.setDesktopSettings(revision!,policy!);
  if(!current())throw new OperationError(method==='POST'?'outcome_unknown':'stale_connection');
  localSupported=true;stamp.value++;return result;
 }
 return {stamp,available:machine=>!!capture(machine),open(machine){
  const owner=capture(machine);if(!owner)throw Error('desktop_unavailable');
  const path=owner.remote?`/api/v1/machine-channels/${uuid(owner.remote.scope_id)}/desktop/${uuid(owner.remote.connection_id)}`:'/api/v1/desktop-share';
  const url=new URL(path,location.href);url.protocol=url.protocol==='https:'?'wss:':'ws:';
  const socket=(opts.socket??((url,protocol)=>new WebSocket(url,protocol)))(url.href,'soda.v1');
  let closed=false;
  const lease:DesktopLease={socket,current:()=>!closed&&owner.current(),release(){if(closed)return;closed=true;leases.delete(lease);socket.close(1000,'desktop retired');}};
  leases.add(lease);return lease;
 },getSettings:()=>settings('GET'),setSettings:(revision,policy)=>settings('POST',revision,policy),refresh(force=false){
  if(force){generation++;localSupported=false;}
  for(const lease of [...leases])if(!lease.current())lease.release();
  stamp.value++;
 }};
}
