import {object,ProtocolError,uuid,type UUID} from './protocol';
export interface DesktopPolicy {enabled:boolean;allowInput:boolean;allowClipboard:boolean}
export interface DesktopSettings {revision:UUID|null;policy:DesktopPolicy;canConfigure:boolean;supported:true;nativePlatform:'linux-portal'|'linux-x11'}
export function desktopSettings(value:unknown):DesktopSettings {
 const r=object(value,['revision','policy','canConfigure','supported','nativePlatform']);
 const p=object(r.policy,['enabled','allowInput','allowClipboard']);
 if(typeof p.enabled!=='boolean'||typeof p.allowInput!=='boolean'||typeof p.allowClipboard!=='boolean'||typeof r.canConfigure!=='boolean'||r.supported!==true||(r.nativePlatform!=='linux-portal'&&r.nativePlatform!=='linux-x11'))throw new ProtocolError();
 return {revision:r.revision===null?null:uuid(r.revision),policy:{enabled:p.enabled,allowInput:p.allowInput,allowClipboard:p.allowClipboard},canConfigure:r.canConfigure,supported:true,nativePlatform:r.nativePlatform};
}
