export type JsonValue = null | boolean | string | number | bigint | JsonObject | readonly JsonValue[];
export interface JsonObject { readonly [key:string]: JsonValue }
export type ErrorKind = 'InvalidInput'|'Busy'|'Unsupported'|'Protocol'|'ObservationLimit'|'Truncated'|'CancelledBeforeSend'|'TimedOutBeforeSend'|'ClosedBeforeSend'|'OutcomeUnknown'|'Transport'|'ShutdownIncomplete'|'Business'|'Internal'|'AlreadyClaimed';
export class SdkError extends Error {
  constructor(kind:ErrorKind,service?:{code:string;message:string});
  readonly kind:ErrorKind;
  readonly service:{readonly code:string;readonly message:string}|undefined;
}
