import {z} from 'zod';
const device=z.object({id:z.uuid(),title:z.string().max(256),online:z.boolean(),busy:z.boolean()}).strict();
const launchTarget=z.object({id:z.string().regex(/^[a-zA-Z0-9_-]{1,256}$/),title:z.string().max(256)}).strict();
export const CdpServerMessage=z.discriminatedUnion('type',[
 z.object({type:z.literal('status'),connected:z.boolean(),title:z.string().max(256),allowInput:z.boolean(),allowFit:z.boolean(),control:z.boolean(),launcherAvailable:z.boolean(),launcherBusy:z.boolean(),launchPending:z.boolean(),devices:z.array(device).max(64)}).strict(),
 z.object({type:z.literal('launchTargets'),targets:z.array(launchTarget).max(32)}).strict(),
 z.object({type:z.literal('invitation'),token:z.string().regex(/^[a-f0-9]{64}$/),expires:z.number().int().nonnegative().max(Number.MAX_SAFE_INTEGER)}).strict(),
 z.object({type:z.literal('error'),message:z.string().max(1024)}).strict(),
 z.object({type:z.literal('frame'),seq:z.number().int().positive().max(Number.MAX_SAFE_INTEGER),width:z.number().int().positive().max(32768),height:z.number().int().positive().max(32768),data:z.string().min(4).max(3*1024*1024).regex(/^[A-Za-z0-9+/]+={0,2}$/)}).strict(),
]);
export function jpegBytes(base64:string):Uint8Array {
 if(base64.length%4!==0)throw Error('invalid JPEG');
 const raw=atob(base64),bytes=Uint8Array.from(raw,c=>c.charCodeAt(0));
 if(bytes.length<4 || bytes[0]!==0xff || bytes[1]!==0xd8 || bytes[2]!==0xff)throw Error('invalid JPEG');
 return bytes;
}
/** Object URLs cannot outlive their owning view or a failed/stale decode. */
export class CdpFrameUrls {
 private readonly urls=new Set<string>();
 constructor(private readonly make:(blob:Blob)=>string=blob=>URL.createObjectURL(blob),private readonly drop:(url:string)=>void=url=>URL.revokeObjectURL(url)){}
 create(base64:string):string {
  const bytes=jpegBytes(base64),url=this.make(new Blob([bytes.buffer as ArrayBuffer],{type:'image/jpeg'}));this.urls.add(url);return url;
 }
 revoke(url:string):void {if(this.urls.delete(url))this.drop(url);}
 clear():void {for(const url of this.urls)this.drop(url);this.urls.clear();}
}
