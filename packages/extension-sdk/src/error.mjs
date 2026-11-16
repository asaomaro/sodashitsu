import { inspect } from 'node:util';
const kinds=new Set(['InvalidInput','Busy','Unsupported','Protocol','ObservationLimit','Truncated','CancelledBeforeSend','TimedOutBeforeSend','ClosedBeforeSend','OutcomeUnknown','Transport','ShutdownIncomplete','Business','Internal','AlreadyClaimed']);
export class SdkError extends Error {
  #kind;
  #service;
  constructor(kind,service=undefined) {
    const fixed=kinds.has(kind)?kind:'Internal';
    super(`extension SDK: ${fixed}`);
    this.name='SdkError';
    this.#kind=fixed;
    if(service!==undefined) this.#service=Object.freeze({code:service.code,message:service.message});
  }
  get kind(){return this.#kind;}
  get service(){return this.#service;}
  [inspect.custom](){return `SdkError(${this.#kind})`;}
  toJSON(){return {kind:this.#kind};}
}
export function fail(kind='Protocol'){throw new SdkError(kind);}
