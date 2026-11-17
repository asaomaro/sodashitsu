export type JsonValue = null | boolean | string | number | bigint | JsonObject | readonly JsonValue[];
export interface JsonObject { readonly [key:string]: JsonValue }
export type ErrorKind = 'InvalidInput'|'Busy'|'Unsupported'|'Protocol'|'ObservationLimit'|'Truncated'|'CancelledBeforeSend'|'TimedOutBeforeSend'|'ClosedBeforeSend'|'OutcomeUnknown'|'Transport'|'ShutdownIncomplete'|'Business'|'Internal'|'AlreadyClaimed';
export class SdkError extends Error {
  constructor(kind:ErrorKind,service?:{code:string;message:string});
  readonly kind:ErrorKind;
  readonly service:{readonly code:string;readonly message:string}|undefined;
}
export interface ConnectOptions { readonly helloTimeoutMs?:number }
export interface CallOptions { readonly timeoutMs?:number; readonly signal?:AbortSignal }
export type TerminationReason = 'Eof'|'ExplicitClose'|'Protocol'|'ObservationLimit'|'Truncated'|'Transport'|'Internal'|'TimedOutBeforeSend';
export interface CloseReport { readonly mode:'streams-closed'|'stdio-released'; readonly reason:TerminationReason; readonly unresolved:number|null }
export interface Hello {
  readonly type:'ext.hello'; readonly v:1; readonly runId:string;
  readonly extension:{readonly id:string;readonly scope:'user'}|{readonly id:string;readonly scope:'project';readonly root:string};
  readonly allow:readonly string[]; readonly onUnresponsive:'pass'|'block';
  readonly methods:readonly string[]; readonly events:readonly string[];
  readonly display:JsonObject; readonly limits:JsonObject;
}
export interface Event { readonly type:string; readonly value:JsonObject }
export interface Session {
  readonly hello:Hello;
  call(method:string,params?:JsonObject,options?:CallOptions):Promise<JsonValue|undefined>;
  nextEvent():Promise<Event|undefined>;
  closed():Promise<CloseReport>;
  close():Promise<CloseReport>;
}
export function connect(input:import('node:stream').Readable,output:import('node:stream').Writable,options?:ConnectOptions):Promise<Session>;
export function stdio(options?:ConnectOptions):Promise<Session>;

/** Current value reference, never an authorization grant. */
export interface CallTarget {
 readonly workspace_id:string; readonly tab_id:string; readonly pane_id:string;
 readonly instance_id:string; readonly run_id:string; readonly registration_version:string;
 readonly extension_key:string;
}
export interface AppCall {
 readonly type:'app.call'; readonly call_id:string; readonly operation:string;
 readonly params:JsonObject; readonly target:CallTarget;
}
/** Returns a strict immutable current DTO; non-app events return undefined. */
export function appCall(event:Event):AppCall|undefined;

export interface ArtifactStamp {
 readonly size:string; readonly device:string; readonly inode:string;
 readonly modified_seconds:string; readonly modified_nanos:number;
}
export interface ArtifactOpen {
 readonly pane_id:string; readonly instance_id:string; readonly path:string;
 readonly kind:'html'|'text'|'image'; readonly stamp:ArtifactStamp;
}
/** Bearer path is secret. Automatic diagnostics redact it. */
export interface ArtifactReference { readonly path:string; readonly expires_in_ms:900000 }
export function artifactStamp(stat:import('node:fs').BigIntStats):ArtifactStamp;
/** One call; never automatically retries an unknown outcome. */
export function artifactOpen(session:Session,params:ArtifactOpen,options?:CallOptions):Promise<ArtifactReference>;
export function artifactClose(session:Session,reference:ArtifactReference,options?:CallOptions):Promise<void>;
