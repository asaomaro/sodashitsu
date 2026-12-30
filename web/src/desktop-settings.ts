import {object,ProtocolError,uuid,type UUID} from './protocol';
export interface DesktopPolicy {
 enabled:boolean;
 allowInput:boolean;
 allowClipboard:boolean;
 allowAudio?:boolean;
 allowMonitors?:boolean;
 allowMicrophone?:boolean;
 microphoneEndpoint?:string;
 allowSystemAudio?:boolean;
 fileRoot?:string;
}
export interface DesktopSettings {revision:UUID|null;policy:DesktopPolicy;canConfigure:boolean;supported:boolean;nativePlatform:'linux-portal'|'linux-x11'|'windows'|'unsupported'}
const POLICY_KEYS=new Set(['enabled','allowInput','allowClipboard','allowAudio','allowMonitors','allowMicrophone','microphoneEndpoint','allowSystemAudio','fileRoot']);
export function isValidDesktopPolicy(policy:unknown):policy is DesktopPolicy {
 if(!policy||typeof policy!=='object'||Array.isArray(policy))return false;
 const p=policy as Record<string,unknown>;
 return (
  typeof p.enabled==='boolean'&&
  typeof p.allowInput==='boolean'&&
  typeof p.allowClipboard==='boolean'&&
  (p.allowAudio===undefined||typeof p.allowAudio==='boolean')&&
  (p.allowMonitors===undefined||typeof p.allowMonitors==='boolean')&&
  (p.allowMicrophone===undefined||typeof p.allowMicrophone==='boolean')&&
  (p.microphoneEndpoint===undefined||typeof p.microphoneEndpoint==='string')&&
  (p.allowSystemAudio===undefined||typeof p.allowSystemAudio==='boolean')&&
  (p.fileRoot===undefined||typeof p.fileRoot==='string')&&
  Object.keys(p).every(k=>POLICY_KEYS.has(k))
 );
}
export function desktopSettings(value:unknown):DesktopSettings {
 const r=object(value,['revision','policy','canConfigure','supported','nativePlatform']);
 const rawPolicy=r.policy;
 if(!rawPolicy||typeof rawPolicy!=='object'||Array.isArray(rawPolicy))throw new ProtocolError();
 const p=rawPolicy as Record<string,unknown>;
 const keys=Object.keys(p);
 if(keys.some(k=>!POLICY_KEYS.has(k)))throw new ProtocolError();
 if(
  typeof p.enabled!=='boolean'||
  typeof p.allowInput!=='boolean'||
  typeof p.allowClipboard!=='boolean'||
  (p.allowAudio!==undefined&&typeof p.allowAudio!=='boolean')||
  (p.allowMonitors!==undefined&&typeof p.allowMonitors!=='boolean')||
  (p.allowMicrophone!==undefined&&typeof p.allowMicrophone!=='boolean')||
  (p.microphoneEndpoint!==undefined&&typeof p.microphoneEndpoint!=='string')||
  (p.allowSystemAudio!==undefined&&typeof p.allowSystemAudio!=='boolean')||
  (p.fileRoot!==undefined&&typeof p.fileRoot!=='string')||
  typeof r.canConfigure!=='boolean'||
  typeof r.supported!=='boolean'||
  (r.nativePlatform!=='linux-portal'&&r.nativePlatform!=='linux-x11'&&r.nativePlatform!=='windows'&&r.nativePlatform!=='unsupported')
 )throw new ProtocolError();
 const policy:DesktopPolicy={
  enabled:p.enabled,
  allowInput:p.allowInput,
  allowClipboard:p.allowClipboard,
  ...(p.allowAudio!==undefined?{allowAudio:p.allowAudio}:{}),
  ...(p.allowMonitors!==undefined?{allowMonitors:p.allowMonitors}:{}),
  ...(p.allowMicrophone!==undefined?{allowMicrophone:p.allowMicrophone}:{}),
  ...(p.microphoneEndpoint!==undefined?{microphoneEndpoint:p.microphoneEndpoint}:{}),
  ...(p.allowSystemAudio!==undefined?{allowSystemAudio:p.allowSystemAudio}:{}),
  ...(p.fileRoot!==undefined?{fileRoot:p.fileRoot}:{}),
 };
 return {revision:r.revision===null?null:uuid(r.revision),policy,canConfigure:r.canConfigure,supported:r.supported,nativePlatform:r.nativePlatform};
}
