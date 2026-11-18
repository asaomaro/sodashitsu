import { object, ProtocolError, type UUID } from './protocol';
import {
  MACHINE_CATALOG_BYTES, MACHINE_RECORD_BYTES, MACHINE_SCOPE_BYTES,
  machineCatalog, machineJSON, machineRecord, machineReference, machineScope, scopeMatches,
  type MachineCatalog, type MachineIntent, type MachineRecord, type MachineReference, type MachineRow, type MachineScope,
} from './machine-model';

const API = '/api/v1/machines';
const DEADLINE_MS = 10_000;
const REQUEST_BYTES = 8 * 1024;
const encoder = new TextEncoder();

export class MachineRequestError extends Error {
  constructor(readonly code: string, readonly reference: MachineReference | null = null) { super(code); }
}

function failureCode(status: number, value: unknown): string {
  const envelope = object(value, ['error']);
  const code = object(envelope.error, ['code']).code;
  const current = ({
    400: ['machine_invalid'],
    401: ['authentication_required'],
    403: ['origin_or_host_rejected'],
    404: ['machine_not_found'],
    409: ['machine_changed'],
    413: ['input_limit'],
    429: ['machine_busy', 'rate_limit'],
    503: ['machine_outcome_unknown', 'machine_unavailable'],
  } as Record<number, readonly string[]>)[status];
  if (typeof code !== 'string' || !current?.includes(code)) throw new ProtocolError();
  return code;
}

async function readJSON(response: Response, maximum: number): Promise<unknown> {
  const media = response.headers.get('content-type');
  const length = response.headers.get('content-length');
  if (!media || media.includes(',') || media.split(';', 1)[0] !== 'application/json' ||
    (length !== null && (!/^\d+$/.test(length) || Number(length) > maximum))) {
    await response.body?.cancel().catch(() => {});
    throw new ProtocolError();
  }
  const reader = response.body?.getReader();
  if (!reader) throw new ProtocolError();
  const decoder = new TextDecoder('utf-8', { fatal: true });
  let lengthRead = 0, raw = '';
  try {
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      lengthRead += value.byteLength;
      if (lengthRead > maximum) throw new ProtocolError();
      raw += decoder.decode(value, { stream: true });
    }
    return machineJSON(raw + decoder.decode(), maximum);
  } finally {
    await reader.cancel().catch(() => {});
  }
}

interface ReceiptOptions {
  readonly signal?: AbortSignal;
  readonly machine?: UUID;
}

interface Request<T> {
  readonly path: string;
  readonly expected: number;
  readonly maximum: number;
  readonly parse: (value: unknown) => T;
  readonly body?: object;
  readonly uncertain?: MachineReference;
  readonly signal?: AbortSignal;
}

/** Management always uses the authenticated root origin, regardless of the workspace on screen. */
export class MachineClient {
  constructor(private readonly fetcher: typeof fetch = (...args) => fetch(...args)) {}

  catalog(signal?: AbortSignal): Promise<MachineCatalog> {
    return this.request({ path: API, expected: 200, maximum: MACHINE_CATALOG_BYTES, parse: machineCatalog, signal });
  }

  open(runtime: UUID, row: MachineRow, signal?: AbortSignal): Promise<MachineScope> {
    if (row.status !== 'online') return Promise.reject(new MachineRequestError('machine_unavailable'));
    return this.request({
      path: API + '/open', expected: 200, maximum: MACHINE_SCOPE_BYTES, signal,
      body: { machine_id: row.id, expected_generation: row.profile_generation },
      parse: value => {
        const scope = machineScope(value);
        if (!scopeMatches(scope, runtime, row)) throw new MachineRequestError('machine_changed');
        return scope;
      },
    });
  }

  change(intent: MachineIntent, signal?: AbortSignal): Promise<MachineRecord> {
    const reference = machineReference({ runtime_id: intent.runtime_id, operation_id: intent.operation_id });
    const machine = intent.change.kind === 'add' ? undefined : intent.change.machine_id;
    return this.request({
      path: API + '/change', body: intent, uncertain: reference, expected: 202, maximum: MACHINE_RECORD_BYTES, signal,
      parse: value => {
        const record = machineRecord(value, reference, machine);
        if (record.machine_id === null) throw new ProtocolError();
        return record;
      },
    });
  }

  status(input: MachineReference, options: ReceiptOptions = {}): Promise<MachineRecord> {
    return this.receipt(input, false, options);
  }

  cancel(input: MachineReference, options: ReceiptOptions = {}): Promise<MachineRecord> {
    return this.receipt(input, true, options);
  }

  private receipt(input: MachineReference, cancel: boolean, options: ReceiptOptions): Promise<MachineRecord> {
    const reference = machineReference({ runtime_id: input.runtime_id, operation_id: input.operation_id });
    return this.request({
      path: API + (cancel ? '/cancel' : '/operation'), body: reference,
      uncertain: cancel ? reference : undefined, expected: 200, maximum: MACHINE_RECORD_BYTES,
      signal: options.signal, parse: value => machineRecord(value, reference, options.machine),
    });
  }

  private async request<T>(request: Request<T>): Promise<T> {
    if (request.signal?.aborted) throw new MachineRequestError('machine_unavailable');
    const body = request.body ? JSON.stringify(request.body) : undefined;
    if (body !== undefined && encoder.encode(body).length > REQUEST_BYTES) {
      throw new MachineRequestError('input_limit');
    }
    const deadline = new AbortController();
    const abort = () => deadline.abort();
    const timer = setTimeout(abort, DEADLINE_MS);
    request.signal?.addEventListener('abort', abort, { once: true });
    const invalid = () => request.uncertain
      ? new MachineRequestError('machine_outcome_unknown', request.uncertain)
      : new MachineRequestError('machine_unavailable');
    try {
      const response = await this.fetcher(request.path, {
        method: body === undefined ? 'GET' : 'POST',
        credentials: 'same-origin',
        redirect: 'error',
        cache: 'no-store',
        signal: deadline.signal,
        ...(body === undefined ? {} : { headers: { 'Content-Type': 'application/json' }, body }),
      });
      if (response.status === request.expected) {
        const value = await readJSON(response, request.maximum);
        if (deadline.signal.aborted) throw invalid();
        return request.parse(value);
      }
      const code = failureCode(response.status, await readJSON(response, 1024));
      if (deadline.signal.aborted || (request.uncertain && response.status === 503)) throw invalid();
      throw new MachineRequestError(code);
    } catch (error) {
      if (error instanceof MachineRequestError) throw error;
      throw invalid();
    } finally {
      clearTimeout(timer);
      request.signal?.removeEventListener('abort', abort);
    }
  }
}
