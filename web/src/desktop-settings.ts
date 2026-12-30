import {object,ProtocolError,uuid,type UUID} from './protocol';
export interface DesktopPolicy {enabled:boolean;allowInput:boolean;allowClipboard:boolean;allowAudio?:boolean}
export interface DesktopSettings {revision:UUID|null;policy:DesktopPolicy;canConfigure:boolean;supported:boolean;nativePlatform:'linux-portal'|'linux-x11'|'windows'|'unsupported'}
export function desktopSettings(value:unknown):DesktopSettings {
 const r=object(value,['revision','policy','canConfigure','supported','nativePlatform']);
 const rawPolicy=r.policy;
 if(!rawPolicy||typeof rawPolicy!=='object'||Array.isArray(rawPolicy))throw new ProtocolError();
 const p=rawPolicy as Record<string,unknown>;
 const keys=Object.keys(p);
 if(keys.some(k=>k!=='enabled'&&k!=='allowInput'&&k!=='allowClipboard'&&k!=='allowAudio'))throw new ProtocolError();
 if(typeof p.enabled!=='boolean'||typeof p.allowInput!=='boolean'||typeof p.allowClipboard!=='boolean'||(p.allowAudio!==undefined&&typeof p.allowAudio!=='boolean')||typeof r.canConfigure!=='boolean'||typeof r.supported!=='boolean'||(r.nativePlatform!=='linux-portal'&&r.nativePlatform!=='linux-x11'&&r.nativePlatform!=='windows'&&r.nativePlatform!=='unsupported'))throw new ProtocolError();
 return {revision:r.revision===null?null:uuid(r.revision),policy:{enabled:p.enabled,allowInput:p.allowInput,allowClipboard:p.allowClipboard,allowAudio:p.allowAudio===true},canConfigure:r.canConfigure,supported:r.supported,nativePlatform:r.nativePlatform};
}
