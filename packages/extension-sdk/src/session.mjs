import { Readable, Writable } from 'node:stream';
import { addAbortListener } from 'node:events';
import { inspect, types } from 'node:util';
import { SdkError, fail } from './error.mjs';
import { Framer, CHUNK_BYTES, READ_BYTES, decodeHostLine, requestLine } from './wire.mjs';

const BYTES = 8 * 1024 * 1024;
const SLOTS = 8;
const aborted = Object.getOwnPropertyDescriptor(AbortSignal.prototype, 'aborted').get;
function deferred() {
  let resolve, reject;
  const promise = new Promise((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}
function dataOptions(value, allowed) {
  if (!value || typeof value !== 'object' || types.isProxy(value)) fail('InvalidInput');
  const prototype = Object.getPrototypeOf(value);
  if (prototype !== Object.prototype && prototype !== null) fail('InvalidInput');
  const result = Object.create(null);
  for (const key of Reflect.ownKeys(value)) {
    const property = Object.getOwnPropertyDescriptor(value, key);
    if (!allowed.includes(key) || !Object.hasOwn(property, 'value')) fail('InvalidInput');
    result[key] = property.value;
  }
  return result;
}
function duration(value, fallback) {
  const number = value === undefined ? fallback : value;
  if (!Number.isSafeInteger(number) || number < 1 || number > 120000) fail('InvalidInput');
  return number;
}
function connectOptions(input, output, options) {
  if (Number(process.versions.node.split('.')[0]) < 24) fail('Unsupported');
  if (types.isProxy(input) || types.isProxy(output) || !(input instanceof Readable) || !(output instanceof Writable)
      || input.readableObjectMode || input.readableEncoding !== null || output.writableObjectMode
      || input.readableFlowing === true || input.listenerCount('data') || input.listenerCount('readable')) fail('InvalidInput');
  const fields = dataOptions(options, ['helloTimeoutMs']);
  return duration(fields.helloTimeoutMs, 5000);
}
export function connect(input, output, options = {}) {
  try {
    return openSession(input, output, options);
  } catch (error) {
    return Promise.reject(error instanceof SdkError ? error : new SdkError('InvalidInput'));
  }
}

// Internal factory: the stdio module supplies the process-lifetime IO strategy.
// It is deliberately absent from the package exports.
export function openSession(input, output, options, lifecycle) {
  const timeout = connectOptions(input, output, options);
  return new Session(input, output, timeout, lifecycle).opened;
}

class Session {
  #input; #output; #streams;
  #listeners = [];
  #phase = 'hello';
  #hello;
  #startup = deferred();
  #closed = deferred();
  #framer = new Framer();
  #pending = new Map();
  #queue = [];
  #outgoing = 0;
  #active;
  #reader;
  #writer;
  #reading = false;
  #deadline;
  #helloTimer;
  #events = [];
  #eventBytes = 0;
  #eventWaiter;
  #terminal = false;
  #errorRead = false;
  #discard = false;
  #reason;
  #unresolved = null;
  #observation;
  #observationTimer;
  #listenerFailure = false;
  #finalizing = false;
  #lifecycle;
  #releaseReady = false;
  #releaseTurn;

  constructor(input, output, timeout, lifecycle) {
    this.#lifecycle = lifecycle;
    this.#input = input;
    this.#output = output;
    this.#streams = [...new Set([input, output])];
    for (const stream of this.#streams) {
      this.#listen(stream, 'error', () => this.#stop('Transport'));
      this.#listen(stream, 'close', () => {
        if (this.#phase !== 'closing' && this.#phase !== 'closed') this.#stop('Transport');
        this.#checkCleanup();
      });
    }
    this.#listen(input, 'readable', () => this.#scheduleRead());
    this.#listen(input, 'end', () => {
      if (this.#phase === 'closing' || this.#phase === 'closed') return;
      this.#framer.finish();
      this.#stop('Eof');
    });
    this.#listen(output, 'drain', () => {
      if (this.#active) { this.#active.drained = true; this.#finishWrite(this.#active); }
    });
    lifecycle?.start();
    if (input.destroyed || output.destroyed || output.writableEnded) this.#stop('Transport');
    else if (input.readableEnded) this.#stop('Eof');
    if (this.#phase === 'hello') {
      this.#helloTimer = setTimeout(this.#safe(() => this.#stop('TimedOutBeforeSend')), timeout);
      this.#scheduleRead();
    }
  }
  get opened() { return this.#startup.promise; }
  get hello() { return this.#hello; }
  [inspect.custom]() { return `Session(phase=${this.#phase},pending=${this.#pending.size},writeBytes=${this.#outgoing})`; }
  #safe(fn) {
    return (...args) => {
      try { fn(...args); }
      catch (error) { this.#stop(error instanceof SdkError ? error.kind : 'Internal'); }
    };
  }
  #listen(stream, event, fn) {
    const wrapped = this.#safe(fn);
    stream.on(event, wrapped);
    this.#listeners.push({ stream, event, fn: wrapped });
  }
  #removeListeners(predicate) {
    this.#listeners = this.#listeners.filter(listener => {
      if (!predicate(listener)) return true;
      try { listener.stream.off(listener.event, listener.fn); return false; }
      catch { this.#listenerFailure = true; return true; }
    });
  }
  #scheduleRead() {
    if (this.#phase === 'closing' || this.#phase === 'closed' || this.#reader || this.#reading) return;
    this.#reader = setImmediate(this.#safe(() => { this.#reader = undefined; this.#read(); }));
  }
  #read() {
    if (this.#phase === 'closing' || this.#phase === 'closed') return;
    this.#reading = true;
    try {
      for (let count = 0; count < 8; count++) {
        if (this.#input.readableLength > BYTES + CHUNK_BYTES) fail('ObservationLimit');
        if (!this.#input.readableLength) this.#input.read(0);
        if (this.#input.readableLength > BYTES + CHUNK_BYTES) fail('ObservationLimit');
        if (!this.#input.readableLength) return;
        // Asking for 8192 unconditionally would wait for a whole window and
        // deadlock a small hello while the host waits for our first request.
        const chunk = this.#input.read(Math.min(this.#input.readableLength, CHUNK_BYTES));
        if (chunk === null) return;
        if (!(chunk instanceof Uint8Array) || chunk.byteLength > CHUNK_BYTES) fail('Protocol');
        for (const line of this.#framer.feed(chunk)) {
          this.#message(decodeHostLine(line), line.byteLength + 1);
          if (this.#phase === 'closing' || this.#phase === 'closed') return;
        }
      }
    } finally {
      this.#reading = false;
      if (this.#phase === 'closing') this.#checkCleanup();
      else if (this.#input.readableLength) this.#scheduleRead();
    }
  }
  #message(message, size) {
    if (message.kind === 'hello') {
      if (this.#phase !== 'hello') fail('Protocol');
      this.#hello = message.value;
      this.#phase = 'ready';
      this.#lifecycle?.ready();
      clearTimeout(this.#helloTimer); this.#helloTimer = undefined;
      this.#startup.resolve(this);
      return;
    }
    if (this.#phase !== 'ready') fail('Protocol');
    if (message.kind === 'reply') {
      const entry = this.#pending.get(message.id);
      if (!entry || entry.state === 'Queued') fail('Protocol');
      this.#pending.delete(entry.id);
      this.#detach(entry);
      if (entry.resolve) {
        if (message.ok) entry.resolve(message.result);
        else entry.reject(new SdkError('Business', message.error));
        entry.resolve = entry.reject = undefined;
      }
      this.#rescheduleDeadline();
      return;
    }
    if (!this.#hello.events.includes(message.type)) fail('Protocol');
    if (message.type === 'ext.panes') {
      const index = this.#events.findIndex(event => event.value.type === 'ext.panes');
      if (index >= 0) { this.#eventBytes -= this.#events[index].size; this.#events.splice(index, 1); }
    }
    if (this.#events.length >= 32 || size > BYTES - this.#eventBytes) fail('ObservationLimit');
    this.#events.push({ value: { type: message.type, value: message.value }, size });
    this.#eventBytes += size;
    this.#flushEvent();
  }
  call(method, params = undefined, options = {}) {
    let entry, reply;
    try {
      if (this.#phase !== 'ready') fail('ClosedBeforeSend');
      const fields = dataOptions(options, ['signal', 'timeoutMs']);
      const timeout = duration(fields.timeoutMs, 10000), signal = fields.signal;
      if (signal !== undefined) {
        if (types.isProxy(signal) || !(signal instanceof AbortSignal)) fail('InvalidInput');
        if (aborted.call(signal)) fail('CancelledBeforeSend');
      }
      const deadline = performance.now() + timeout;
      if (this.#pending.size >= SLOTS) fail('Busy');
      const request = requestLine(method, params);
      if (this.#pending.size >= SLOTS || request.bytes.length > BYTES - this.#outgoing) fail('Busy');
      reply = deferred();
      entry = { id: request.id, state: 'Queued', deadline, resolve: reply.resolve, reject: reply.reject };
      const job = { entry, bytes: request.bytes, returned: false, callback: false, drained: false, needDrain: false };
      entry.job = job;
      this.#pending.set(entry.id, entry);
      this.#queue.push(job);
      this.#outgoing += job.bytes.length;
      if (signal !== undefined) entry.abort = addAbortListener(signal, this.#safe(() => this.#expire(entry, 'CancelledBeforeSend')));
      this.#rescheduleDeadline();
      this.#scheduleWrite();
      return reply.promise;
    } catch (error) {
      const fixed = error instanceof SdkError ? error : new SdkError('InvalidInput');
      if (entry) { this.#expire(entry, fixed.kind); return reply.promise; }
      return Promise.reject(fixed);
    }
  }
  #detach(entry) {
    const disposable = entry.abort; entry.abort = undefined; entry.deadline = undefined;
    try { disposable?.[Symbol.dispose](); }
    catch { this.#listenerFailure = true; this.#stop('Internal'); }
  }
  #reject(entry, kind) {
    this.#detach(entry);
    if (entry.reject) entry.reject(new SdkError(kind));
    entry.resolve = entry.reject = undefined;
  }
  #release(job) {
    if (job.bytes) { this.#outgoing -= job.bytes.length; job.bytes = undefined; }
  }
  #expire(entry, before) {
    if (!this.#pending.has(entry.id)) return;
    if (entry.state === 'Queued') {
      this.#pending.delete(entry.id);
      const index = this.#queue.indexOf(entry.job);
      if (index >= 0) { this.#release(entry.job); this.#queue.splice(index, 1); }
      this.#reject(entry, before);
    } else this.#reject(entry, 'OutcomeUnknown');
    this.#rescheduleDeadline();
  }
  #rescheduleDeadline() {
    clearTimeout(this.#deadline); this.#deadline = undefined;
    if (this.#phase !== 'ready') return;
    let earliest = Infinity;
    for (const entry of this.#pending.values()) if (entry.deadline !== undefined) earliest = Math.min(earliest, entry.deadline);
    if (earliest !== Infinity) this.#deadline = setTimeout(this.#safe(() => {
      this.#deadline = undefined;
      const now = performance.now();
      for (const entry of this.#pending.values()) if (entry.deadline !== undefined && entry.deadline <= now) this.#expire(entry, 'TimedOutBeforeSend');
      this.#rescheduleDeadline();
    }), Math.max(0, earliest - performance.now()));
  }
  #scheduleWrite() {
    if (this.#phase !== 'ready' || this.#active || this.#writer || !this.#queue.length) return;
    this.#writer = setImmediate(this.#safe(() => { this.#writer = undefined; this.#write(); }));
  }
  #write() {
    if (this.#phase !== 'ready' || this.#active) return;
    const job = this.#queue[0];
    if (!job) return;
    if (job.entry.deadline <= performance.now()) { this.#expire(job.entry, 'TimedOutBeforeSend'); this.#scheduleWrite(); return; }
    this.#queue.shift();
    this.#active = job; job.entry.state = 'Writing';
    try {
      const accepted = this.#output.write(job.bytes, this.#safe(error => {
        job.callback = true;
        if (error) { job.needDrain = false; this.#stop('Transport'); }
        this.#finishWrite(job);
      }));
      job.needDrain = !accepted;
      job.returned = true;
      this.#finishWrite(job);
    } catch {
      job.returned = job.callback = true; job.needDrain = false;
      this.#stop('Transport'); this.#finishWrite(job);
    }
  }
  #finishWrite(job) {
    if (this.#active !== job || !job.returned || !job.callback) return;
    if (job.needDrain && !job.drained && !(this.#phase === 'closing' && this.#output.closed)) return;
    job.entry.state = 'Sent'; job.entry.job = undefined;
    this.#release(job); this.#active = undefined;
    if (this.#phase === 'closing') this.#checkCleanup();
    else this.#scheduleWrite();
  }
  nextEvent() {
    if (this.#eventWaiter) return Promise.reject(new SdkError('Busy'));
    this.#eventWaiter = deferred();
    const promise = this.#eventWaiter.promise;
    this.#flushEvent();
    return promise;
  }
  #flushEvent() {
    if (!this.#eventWaiter) return;
    if (this.#events.length) {
      const event = this.#events.shift(); this.#eventBytes -= event.size;
      const waiter = this.#eventWaiter; this.#eventWaiter = undefined; waiter.resolve(event.value);
    } else if (this.#terminal) {
      const waiter = this.#eventWaiter; this.#eventWaiter = undefined;
      if (!this.#discard && !this.#errorRead && !['Eof', 'ExplicitClose'].includes(this.#reason)) {
        this.#errorRead = true; waiter.reject(new SdkError(this.#reason));
      } else waiter.resolve(undefined);
    }
  }
  closed() { return this.#closed.promise; }
  close() {
    this.#discard = true; this.#events = []; this.#eventBytes = 0;
    this.#stop('ExplicitClose'); this.#flushEvent();
    if (!this.#observation) {
      if (this.#phase === 'closed') this.#observation = this.#closed.promise;
      else {
        const wait = deferred(); this.#observation = wait.promise;
        this.#observationTimer = setTimeout(() => wait.reject(new SdkError('ShutdownIncomplete')), 5000);
        this.#closed.promise.then(report => { clearTimeout(this.#observationTimer); this.#observationTimer = undefined; wait.resolve(report); });
      }
    }
    return this.#observation;
  }
  #stop(reason) {
    if (this.#phase === 'closing' || this.#phase === 'closed') return;
    this.#phase = 'closing'; this.#reason = reason; this.#unresolved = this.#pending.size;
    this.#startup.reject(new SdkError(reason === 'Eof' || reason === 'ExplicitClose' ? 'ClosedBeforeSend' : reason));
    clearTimeout(this.#helloTimer); clearTimeout(this.#deadline);
    this.#helloTimer = this.#deadline = undefined;
    clearImmediate(this.#reader); clearImmediate(this.#writer); this.#reader = this.#writer = undefined;
    this.#removeListeners(listener => listener.stream === this.#input && ['readable', 'end'].includes(listener.event));
    this.#framer = new Framer();
    for (const entry of this.#pending.values()) this.#reject(entry, entry.state === 'Queued' ? 'ClosedBeforeSend' : 'OutcomeUnknown');
    this.#pending.clear();
    for (const job of this.#queue) this.#release(job);
    this.#queue = [];
    if (this.#lifecycle) {
      try { this.#lifecycle.stop(this.#safe(() => this.#checkCleanup())); }
      catch { this.#listenerFailure = true; }
    } else {
      for (const stream of this.#streams) {
        try { if (!stream.destroyed) stream.destroy(); }
        catch { /* Still owned: actual close remains a prerequisite. */ }
      }
    }
    this.#checkCleanup();
  }
  #checkCleanup() {
    if (this.#phase !== 'closing' || this.#reading || this.#listenerFailure || this.#finalizing) return;
    if (this.#active) { this.#finishWrite(this.#active); return; }
    if (this.#lifecycle) {
      if (!this.#lifecycle.readReleased()) return;
      if (!this.#releaseReady) {
        // Write callbacks can precede their error event. Retain error ownership
        // through the next turn before removing listeners from process stdio.
        this.#releaseTurn ??= setImmediate(this.#safe(() => {
          this.#releaseTurn = undefined; this.#releaseReady = true; this.#checkCleanup();
        }));
        return;
      }
    } else if (!this.#streams.every(stream => stream.closed)) return;
    this.#finalizing = true;
    this.#removeListeners(() => true);
    if (this.#listenerFailure) { this.#finalizing = false; return; }
    this.#phase = 'closed'; this.#input = this.#output = undefined; this.#streams = [];
    this.#terminal = true;
    const mode = this.#lifecycle ? 'stdio-released' : 'streams-closed';
    this.#lifecycle?.released(); this.#lifecycle = undefined;
    this.#closed.resolve(Object.freeze({ mode, reason: this.#reason, unresolved: this.#unresolved }));
    this.#flushEvent();
  }
}
