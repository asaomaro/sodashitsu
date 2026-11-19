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

export type TaskKind = 'claude'|'codex'|'muse'|'agy'|'copilot';
export type TaskState = 'preparing'|'ready'|'queued'|'creating'|'committed'|'started'|'failed'|'cancelled'|'unknown';
export type TaskErrorCode = 'task_file_invalid'|'task_changed'|'task_unavailable'|'task_stale'|'task_cancelled'|'task_busy'|'task_save_failed'|'task_spawn_failed'|'task_internal'|'task_result_unknown';
export interface TaskTarget { readonly pane_id:string; readonly instance_id:string }
export interface TaskPrepare extends TaskTarget { readonly kind:TaskKind; readonly task_file:string }
export interface TaskRef { readonly task_id:string }
export interface TaskKinds { readonly kinds:readonly { readonly kind:TaskKind; readonly available:boolean }[] }
export interface TaskStatus {
 readonly task_id:string; readonly kind:TaskKind; readonly task_file:string;
 readonly state:TaskState; readonly pane_id:string|null; readonly run_id:string|null;
 readonly error:TaskErrorCode|null; readonly save_effect:'none'|'replaced'|'unknown';
 readonly cleanup_incomplete:boolean; readonly cancel_allowed:boolean;
}
/** One call each. No automatic retry or polling; unknown outcomes require known-ID status. */
export function taskKinds(session:Session,params:TaskTarget,options?:CallOptions):Promise<TaskKinds>;
export function taskPrepare(session:Session,params:TaskPrepare,options?:CallOptions):Promise<TaskStatus>;
export type TaskOperatorEngine = 'claude' | 'codex';
export interface TaskOperatorRequest extends TaskTarget {
 readonly kind: TaskOperatorEngine;
 readonly task_file: string;
}
export interface TaskOperatorRef { readonly request_id: string }
export type TaskOperatorSummary = TaskOperatorRequest & TaskOperatorRef & {
 readonly workspace_id: string;
 readonly extension: string;
} & ({
 readonly state: 'preparing' | 'pending' | 'claimed' | 'launched' | 'unknown' | 'cancelled' | 'rejected';
 readonly failure: null;
} | {
 readonly state: 'failed';
 readonly failure: 'target_changed' | 'invalid_file' | 'timeout' | 'unavailable'
  | 'engine_unavailable' | 'project_changed' | 'cancelled' | 'save_failed' | 'spawn_failed' | 'capacity' | 'internal';
});
export function taskOperatorRequest(session:Session,params:TaskOperatorRequest,options?:CallOptions):Promise<TaskOperatorSummary>;
export function taskOperatorStatus(session:Session,params:TaskOperatorRef,options?:CallOptions):Promise<TaskOperatorSummary>;
export function taskOperatorCancel(session:Session,params:TaskOperatorRef,options?:CallOptions):Promise<TaskOperatorSummary>;
export interface TaskOperatorPrompt extends TaskTarget, TaskOperatorRef { readonly task_file:string }
export interface TaskOperatorPromptRef extends TaskTarget, TaskOperatorRef { readonly instruction_id:string }
export interface TaskOperatorPromptReceipt extends TaskOperatorRef {
 readonly instruction_id:string;
 readonly task_file:string;
 readonly state:'queued'|'delivering'|'sent'|'failed'|'unknown';
}
export function taskOperatorPrompt(session:Session,params:TaskOperatorPrompt,options?:CallOptions):Promise<TaskOperatorPromptReceipt>;
export function taskOperatorPromptStatus(session:Session,params:TaskOperatorPromptRef,options?:CallOptions):Promise<TaskOperatorPromptReceipt>;
export function taskStart(session:Session,params:TaskRef,options?:CallOptions):Promise<TaskStatus>;
export function taskStatus(session:Session,params:TaskRef,options?:CallOptions):Promise<TaskStatus>;
export function taskCancel(session:Session,params:TaskRef,options?:CallOptions):Promise<TaskStatus>;
