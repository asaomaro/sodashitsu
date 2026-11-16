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
