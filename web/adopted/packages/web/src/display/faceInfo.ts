import type { DisplayInfo as OriginalDisplayInfo } from "@sodashitsu/protocol";
import type { DisplayMetadata } from "../../../../../src/displays";
/** Only facts provided by the native display metadata. */
export type NativeDisplayInfo = Omit<OriginalDisplayInfo,"rev"|"bytes"|"updatedAt"> & { version:string; metadata:DisplayMetadata };
/** Local layout projection from a real builtin view binding, not a native display. */
export type BuiltinDisplayInfo = Omit<OriginalDisplayInfo,"rev"|"bytes"|"updatedAt"|"source"> & {source:{type:'builtin';id:'workspace';scope:'user'};version?:never;metadata?:never};
export type DisplayInfo = NativeDisplayInfo | BuiltinDisplayInfo;
export function faceInfo(m:DisplayMetadata):NativeDisplayInfo {
  return {id:m.id,paneId:m.pane_id,version:m.version,name:m.name,kind:m.kind,format:m.format,title:m.title ?? m.name,size:m.size,collapsed:m.collapsed,
    ...(m.dock ? {dock:m.dock}:{}),...(m.edge ? {edge:m.edge}:{}),
    ...(m.owner.scope==='pane'?{}:{source:{type:'extension' as const,id:m.owner.extension_id,scope:m.owner.scope}}),metadata:m};
}
