import { fstatSync } from 'node:fs';
import { Socket } from 'node:net';
import { isMainThread } from 'node:worker_threads';
import { SdkError, fail } from './error.mjs';
import { openSession } from './session.mjs';

const ownerKey = Symbol.for('sodashitsu.extension-sdk.stdio.owner');
function pipe(fd) {
  const stat = fstatSync(fd);
  return stat.isFIFO() || stat.isSocket();
}
export function stdio(options = {}) {
  let owner, claimed = false;
  try {
    if (process.platform !== 'linux' || !isMainThread || !pipe(0) || !pipe(1)) fail('Unsupported');
    const input = process.stdin, output = process.stdout;
    if (!(input instanceof Socket) || !(output instanceof Socket)
        || typeof input.ref !== 'function' || typeof input.unref !== 'function') fail('Unsupported');
    if (!Object.hasOwn(process, ownerKey)) {
      Object.defineProperty(process, ownerKey, { value: { phase: 'free' } });
    }
    owner = process[ownerKey];
    if (owner.phase !== 'free') fail('AlreadyClaimed');
    if (output.writableLength || output.writableNeedDrain) fail('Busy');
    owner.phase = 'opening'; claimed = true;
    let readReleased = false;
    const lifecycle = {
      start() { input.ref(); },
      ready() { owner.phase = 'permanent'; },
      stop(done) {
        input.pause();
        setImmediate(() => {
          // stdin.pause schedules readStop on nextTick. unref is public and
          // releases event-loop liveness, without claiming to close fd 0.
          input.unref(); readReleased = true; done();
        });
      },
      readReleased() { return readReleased; },
      released() { if (owner.phase === 'opening') owner.phase = 'free'; },
    };
    return openSession(input, output, options, lifecycle);
  } catch (error) {
    // Synchronous validation failed before the Session acquired IO.
    if (claimed) owner.phase = 'free';
    return Promise.reject(error instanceof SdkError ? error : new SdkError('Unsupported'));
  }
}
