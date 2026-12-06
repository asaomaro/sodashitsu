import {object,ProtocolError,uuid,type UUID} from './protocol';
export interface DesktopPolicy {enabled:boolean;allowInput:boolean}
export interface DesktopSettings {revision:UUID|null;policy:DesktopPolicy;canConfigure:boolean;supported:true;nativePlatform:'linux-portal'}
export function desktopSettings(value:unknown):DesktopSettings {
 const r=object(value,['revision','policy','canConfigure','supported','nativePlatform']);
 const p=object(r.policy,['enabled','allowInput']);
 if(typeof p.enabled!=='boolean'||typeof p.allowInput!=='boolean'||typeof r.canConfigure!=='boolean'||r.supported!==true||r.nativePlatform!=='linux-portal')throw new ProtocolError();
 return {revision:r.revision===null?null:uuid(r.revision),policy:{enabled:p.enabled,allowInput:p.allowInput},canConfigure:r.canConfigure,supported:true,nativePlatform:'linux-portal'};
}
