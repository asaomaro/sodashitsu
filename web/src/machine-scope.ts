import { OperationError, type Environment, type Socket } from './client';
import { uuid } from './protocol';
import type { MachineCapability, MachineScope } from './machine-model';

const workspaceReads = new Set(['/api/v1/state', '/api/v1/session']);
const workspaceWrites = new Set(['/api/v1/workspaces', '/api/v1/workspace-operations', '/api/v1/terminal-launch']);
const fileReads = new Set(['/api/v1/files/scope', '/api/v1/files/list', '/api/v1/files/read', '/api/v1/files/search']);
const gitReads = new Set(['/api/v1/files/git-history', '/api/v1/files/git-graph', '/api/v1/files/git-status', '/api/v1/files/git-commit-diff', '/api/v1/files/git-worktree-diff']);
const workReads = new Set(['/api/v1/work/inspect', '/api/v1/work/read']);
const agentRead = '/api/v1/agents/observe';
const terminalFiles = new Set(['/api/v1/terminal-files/resolve', '/api/v1/terminal-files/prepare', '/api/v1/terminal-files/status', '/api/v1/terminal-files/cancel']);

function canonicalId(value: string | undefined): boolean {
  try { return value !== undefined && uuid(value) === value; } catch { return false; }
}

export function machineHttpAllowed(method: string, path: string, capabilities: readonly MachineCapability[]): boolean {
  if (method === 'GET' && workspaceReads.has(path)) return true;
  if (method === 'POST') {
    if (workspaceWrites.has(path)) return true;
    if (fileReads.has(path)) return capabilities.includes('files-read-v1');
    if (gitReads.has(path)) return capabilities.includes('git-read-v1');
    if (workReads.has(path)) return capabilities.includes('work-read-v1');
    if (path === agentRead) return capabilities.includes('agent-observe-v1');
    if (terminalFiles.has(path)) return capabilities.includes('terminal-file-download-v1');
  }
  if (path.length > 512) return false;
  const segments = path.split('/');
  const [start, api, version, kind, id, action] = segments;
  if (start !== '' || api !== 'api' || version !== 'v1' || !canonicalId(id)) return false;
  if (kind === 'workspaces' && segments.length === 5 && method === 'DELETE') return true;
  if (kind !== 'panes' || !capabilities.includes('terminal-v1')) return false;
  if (segments.length === 5) return method === 'GET';
  if (segments.length !== 6) return false;
  return method === 'GET' && action === 'status' ||
    method === 'POST' && (action === 'start' || action === 'stop' || action === 'resize');
}

interface Binding {
  readonly scope: MachineScope;
  readonly controller: AbortController;
}
type Connect = (path: string) => Socket;
const browserSocket: Connect = path => new WebSocket(
  `${location.protocol === 'https:' ? 'wss:' : 'ws:'}//${location.host}${path}`, 'soda.v1',
);

function sameRealm(a: MachineScope, b: MachineScope): boolean {
  return a.scope_id === b.scope_id && a.runtime_id === b.runtime_id
    && a.machine_id === b.machine_id && a.profile_generation === b.profile_generation
    && a.peer_instance_id === b.peer_instance_id;
}

/** Keep one active scope opening and recheck the latest advertised binding on settlement. */
export class MachineRecovery {
  private job: Promise<void> | null = null;
  private requested = false;

  constructor(private readonly attempt: () => Promise<void>, private readonly needsRestore: () => boolean) {}

  request(): Promise<void> {
    if (this.job) {
      this.requested = true;
      return this.job;
    }
    this.job = Promise.resolve().then(async () => {
      try {
        do {
          this.requested = false;
          await this.attempt();
        } while (this.requested && this.needsRestore());
      } finally {
        this.job = null;
      }
    });
    return this.job;
  }
}

/** A visible remote workspace can rotate its physical binding only inside the same verified realm. */
export class MachineTransport {
  readonly environment: Environment;
  #binding: Binding | null;
  #socket: Socket | null = null;
  #disposed = false;

  constructor(readonly identity: MachineScope, fetcher: typeof fetch = (...args) => fetch(...args),
    connect: Connect = browserSocket) {
    this.#binding = { scope: identity, controller: new AbortController() };
    this.environment = Object.freeze({
      fetch: (input: RequestInfo | URL, init?: RequestInit) => this.fetch(fetcher, input, init),
      socket: () => this.socket(connect),
      binding: () => this.#binding,
      terminalFileSupported: (expected: object) => this.#binding === expected && this.#binding.scope.capabilities.includes('terminal-file-download-v1'),
      terminalFileDownloadUrl: (expected: object | undefined, id: string) => {
        const binding = this.binding();
        if (binding !== expected || !binding.scope.capabilities.includes('terminal-file-download-v1')) throw new OperationError('stale_connection');
        uuid(id);
        return `/api/v1/machine-channels/${binding.scope.scope_id}/terminal-file-download/${binding.scope.connection_id}/${id}`;
      },
      sleep: (ms: number) => new Promise<void>(resolve => setTimeout(resolve, ms)),
    });
  }

  get connection() { return this.#binding?.scope.connection_id ?? null; }
  get capabilities(): readonly MachineCapability[] | undefined { return this.#binding?.scope.capabilities; }

  rebind(scope: MachineScope): boolean {
    if (this.#disposed || !sameRealm(this.identity, scope)) return false;
    if (this.#binding?.scope.connection_id !== scope.connection_id) {
      this.suspend();
      this.#binding = { scope, controller: new AbortController() };
    }
    return true;
  }

  suspend(): void {
    const binding = this.#binding;
    this.#binding = null;
    binding?.controller.abort();
    this.#socket?.close();
    this.#socket = null;
  }

  dispose(): void {
    this.#disposed = true;
    this.suspend();
  }

  private binding(): Binding {
    if (!this.#binding) throw new OperationError('stale_connection');
    return this.#binding;
  }

  private async fetch(fetcher: typeof fetch, input: RequestInfo | URL, init?: RequestInit): Promise<Response> {
    const binding = this.binding();
    if (typeof input !== 'string' || !machineHttpAllowed(init?.method ?? 'GET', input, binding.scope.capabilities)) {
      throw new OperationError('unsupported');
    }
    const signal = init?.signal
      ? AbortSignal.any([init.signal, binding.controller.signal])
      : binding.controller.signal;
    const headers = new Headers(init?.headers);
    headers.set('Soda-Machine-Connection-Id', binding.scope.connection_id);
    const path = `/api/v1/machine-channels/${binding.scope.scope_id}${input}`;
    const response = await fetcher(path, { ...init, credentials: 'same-origin', cache: 'no-store', redirect: 'error', headers, signal });
    if (signal.aborted || this.#binding !== binding) {
      await response.body?.cancel().catch(() => {});
      throw new OperationError('stale_connection');
    }
    return response;
  }

  private socket(connect: Connect): Socket {
    const { scope } = this.binding();
    this.#socket?.close();
    const socket = connect(`/api/v1/machine-channels/${scope.scope_id}/ws/${scope.connection_id}`);
    this.#socket = socket;
    return socket;
  }
}
