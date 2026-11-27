import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';
import { OperationError, type Client } from './client';
export type ScheduleTrigger = {
    kind: 'once';
    at_ms: number;
} | {
    kind: 'interval';
    start_ms: number;
    every_minutes: number;
};
export type ScheduleAction = {
    kind: 'agent';
    pane_id: UUID;
    text: string;
} | {
    kind: 'command';
    workspace_id: UUID;
    command: string;
};
export interface ScheduleDraft {
    label: string;
    enabled: boolean;
    trigger: ScheduleTrigger;
    action: ScheduleAction;
    timeout_seconds: number;
}
export interface ScheduleJob {
    id: UUID;
    draft: ScheduleDraft;
    next_ms: number | null;
    updated_ms: number;
}
export type ScheduleRunState = {
    phase: 'running';
} | {
    phase: 'finished';
    kind: 'sent' | 'unknown' | 'succeeded' | 'failed' | 'interrupted';
    at_ms: number;
    exit_code: number | null;
    output: string;
};
export interface ScheduleRun {
    id: UUID;
    job_id: UUID;
    draft: ScheduleDraft;
    started_ms: number;
    state: ScheduleRunState;
}
export interface ScheduleDocument {
    schema_version: 1;
    revision: number;
    jobs: ScheduleJob[];
    runs: ScheduleRun[];
}
export interface ScheduleReceipt {
    id: UUID;
    revision: number;
}
const MAX_TIME = 253402300799999, MAX_BYTES = 8 * 1024 * 1024;
const ms = (v: unknown) => integer(v, 0, MAX_TIME);
const bool = (value: unknown): boolean => {
    if (typeof value !== 'boolean') throw new ProtocolError();
    return value;
};
export function scheduleDraft(value: unknown): ScheduleDraft {
    const v = object(value, ['label', 'enabled', 'trigger', 'action', 'timeout_seconds']);
    const label = text(v.label, 400);
    if (!label.trim() || [...label].length > 100 || /[\x00-\x1f\x7f-\x9f]/u.test(label))
        throw new ProtocolError();
    const t = v.trigger as Record<string, unknown>;
    let trigger: ScheduleTrigger;
    if (t?.kind === 'once') {
        const x = object(t, ['kind', 'at_ms']);
        trigger = { kind: 'once', at_ms: ms(x.at_ms) };
    }
    else {
        const x = object(t, ['kind', 'start_ms', 'every_minutes']);
        if (x.kind !== 'interval')
            throw new ProtocolError();
        trigger = { kind: 'interval', start_ms: ms(x.start_ms), every_minutes: integer(x.every_minutes, 1, 525600) };
    }
    const a = v.action as Record<string, unknown>;
    let action: ScheduleAction;
    if (a?.kind === 'agent') {
        const x = object(a, ['kind', 'pane_id', 'text']);
        const body = text(x.text, 16384);
        if (!body.trim() || /[\x00-\x08\x0b\x0c\x0e-\x1f\x7f-\x9f]/u.test(body))
            throw new ProtocolError();
        action = { kind: 'agent', pane_id: uuid(x.pane_id), text: body };
    }
    else {
        const x = object(a, ['kind', 'workspace_id', 'command']);
        if (x.kind !== 'command')
            throw new ProtocolError();
        const body = text(x.command, 16384);
        if (!body.trim() || body.includes('\0'))
            throw new ProtocolError();
        action = { kind: 'command', workspace_id: uuid(x.workspace_id), command: body };
    }
    return { label, enabled: bool(v.enabled), trigger, action, timeout_seconds: integer(v.timeout_seconds, 1, 86400) };
}
export function scheduleDocument(value: unknown): ScheduleDocument {
    const v = object(value, ['schema_version', 'revision', 'jobs', 'runs']);
    if (v.schema_version !== 1 || !Array.isArray(v.jobs) || v.jobs.length > 128 || !Array.isArray(v.runs) || v.runs.length > 500)
        throw new ProtocolError();
    const jobs = v.jobs.map(raw => {
        const x = object(raw, ['id', 'draft', 'next_ms', 'updated_ms']);
        const row = { id: uuid(x.id), draft: scheduleDraft(x.draft),
            next_ms: x.next_ms === null ? null : ms(x.next_ms), updated_ms: ms(x.updated_ms) };
        if (row.draft.enabled !== (row.next_ms !== null)) throw new ProtocolError();
        if (row.next_ms !== null) {
            const trigger = row.draft.trigger;
            if (trigger.kind === 'once' && row.next_ms !== trigger.at_ms) throw new ProtocolError();
            if (trigger.kind === 'interval' && (row.next_ms < trigger.start_ms ||
                (row.next_ms - trigger.start_ms) % (trigger.every_minutes * 60000) !== 0)) throw new ProtocolError();
        }
        return row;
    });
    const runs = v.runs.map(raw => {
        const x = object(raw, ['id', 'job_id', 'draft', 'started_ms', 'state']);
        const s = x.state as Record<string, unknown>;
        let state: ScheduleRunState;
        if (s?.phase === 'running') {
            object(s, ['phase']);
            state = { phase: 'running' };
        }
        else {
            const y = object(s, ['phase', 'kind', 'at_ms', 'exit_code', 'output']);
            if (y.phase !== 'finished' || !['sent', 'unknown', 'succeeded', 'failed', 'interrupted'].includes(String(y.kind)))
                throw new ProtocolError();
            state = { phase: 'finished', kind: y.kind as Extract<ScheduleRunState, {
                    phase: 'finished';
                }>['kind'], at_ms: ms(y.at_ms), exit_code: y.exit_code === null ? null : integer(y.exit_code, -2147483648, 2147483647), output: text(y.output, 32768) };
        }
        const row = { id: uuid(x.id), job_id: uuid(x.job_id), draft: scheduleDraft(x.draft), started_ms: ms(x.started_ms), state };
        if (state.phase === 'finished') {
            if (state.at_ms < row.started_ms || [...state.output].length > 8192) throw new ProtocolError();
            if (state.kind === 'sent' || state.kind === 'unknown') {
                if (row.draft.action.kind !== 'agent' || state.exit_code !== null) throw new ProtocolError();
            } else if (state.kind === 'succeeded') {
                if (row.draft.action.kind !== 'command' || state.exit_code !== 0) throw new ProtocolError();
            } else if (state.kind === 'interrupted' && state.exit_code !== null ||
                state.kind === 'failed' && state.exit_code !== null &&
                (row.draft.action.kind !== 'command' || state.exit_code === 0)) throw new ProtocolError();
        }
        return row;
    });
    const ids = new Set<string>();
    for (const row of [...jobs, ...runs]) {
        if (ids.has(row.id))
            throw new ProtocolError();
        ids.add(row.id);
    }
    const jobIds = new Set([...jobs.map(job => job.id), ...runs.map(run => run.job_id)]);
    const active = new Set<UUID>();
    for (const run of runs) {
        if (jobIds.has(run.id)) throw new ProtocolError();
        if (run.state.phase === 'running') {
            if (active.has(run.job_id)) throw new ProtocolError();
            active.add(run.job_id);
        }
    }
    if (active.size > 4) throw new ProtocolError();
    const revision = integer(v.revision, 0, Number.MAX_SAFE_INTEGER);
    if (revision === 0 && (jobs.length || runs.length))
        throw new ProtocolError();
    return { schema_version: 1, revision, jobs, runs };
}
export function formatScheduleTime(value: number): string { const d = new Date(ms(value)), p = (n: number) => String(n).padStart(2, '0'); return `${String(d.getFullYear()).padStart(4, '0')}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`; }
export function parseScheduleTime(value: string, original?: number): number {
    if (original !== undefined && value === formatScheduleTime(original))
        return ms(original);
    const match = /^(\d{4})-(\d\d)-(\d\d)T(\d\d):(\d\d)$/.exec(value);
    if (!match)
        throw new ProtocolError();
    const [y, mo, d, h, mi] = match.slice(1).map(Number);
    if (y! < 1 || mo! < 1 || mo! > 12 || d! < 1 || h! > 23 || mi! > 59)
        throw new ProtocolError();
    const check = new Date(0);
    check.setUTCFullYear(y!, mo! - 1, d!);
    check.setUTCHours(h!, mi!, 0, 0);
    if (check.getUTCFullYear() !== y || check.getUTCMonth() !== mo! - 1 || check.getUTCDate() !== d)
        throw new ProtocolError();
    return ms(new Date(value).getTime());
}

type Operation = 'create' | 'update' | 'remove' | 'run';

export class ScheduleController {
    document: ScheduleDocument | null = null;
    error: string | null = null;
    private active = true;
    private started = false;
    private readonly current: () => boolean;
    private required = 0;
    private reading: Promise<void> | null = null;
    private pending = new Set<string>();
    private retire!: () => void;
    private readonly disposed = new Promise<void>(resolve => { this.retire = resolve; });

    constructor(private client: Client, private changed: () => void) {
        const connected = client.scheduleConnection();
        this.current = () => this.active && connected();
    }

    async start(): Promise<void> {
        try {
            const revision = await this.client.watchSchedules(this.current, value => {
                if (!this.current()) return;
                this.required = Math.max(this.required, value);
                if (this.started) void this.refresh();
            });
            if (!this.current()) return;
            this.required = Math.max(this.required, revision);
            this.started = true;
            await this.refresh();
        } catch (error) {
            if (this.current()) {
                this.error = error instanceof OperationError ? error.code : 'unavailable';
                this.changed();
            }
        }
    }

    dispose(): void {
        void this.client.unwatchSchedules(this.current).catch(() => {});
        this.active = false;
        this.retire();
    }

    busy(id: string, operation: Operation): boolean {
        return this.pending.has(`${id}:${operation}`);
    }

    refresh(): Promise<void> {
        if (this.reading) return this.reading;
        const read = async () => {
            while (this.current() && this.started) {
                const raw = await this.client.scheduleHttp(
                    '/api/v1/schedules', {}, this.current, MAX_BYTES, 200, this.disposed,
                );
                const document = scheduleDocument(raw);
                if (!this.current()) return;
                if (document.revision < (this.document?.revision ?? 0) || document.revision < this.required) {
                    await new Promise(resolve => setTimeout(resolve, 100));
                    continue;
                }
                this.document = document;
                this.error = null;
                this.changed();
                if (document.revision >= this.required) return;
            }
        };
        this.reading = read().catch(error => {
            if (this.current()) {
                this.error = error instanceof OperationError ? error.code : 'unavailable';
                this.changed();
            }
        }).finally(() => {
            this.reading = null;
            if (this.current() && this.error === null && this.document && this.document.revision < this.required) {
                void this.refresh();
            }
        });
        return this.reading;
    }

    private async mutate(key: string, operation: Operation, id?: UUID, draft?: ScheduleDraft): Promise<ScheduleReceipt> {
        const tag = `${key}:${operation}`;
        if (!this.current()) throw new OperationError('stale_connection');
        if (this.pending.has(tag)) throw new OperationError('busy');
        this.pending.add(tag);
        this.changed();
        try {
            const body = draft ? JSON.stringify(scheduleDraft(draft)) : undefined;
            const path = id ? `/api/v1/schedules/${uuid(id)}${operation === 'run' ? '/run' : ''}` : '/api/v1/schedules';
            const method = operation === 'update' ? 'PUT' : operation === 'remove' ? 'DELETE' : 'POST';
            const expected = operation === 'create' ? 201 : operation === 'run' ? 202 : 200;
            const raw = await this.client.scheduleHttp(path, {
                method, ...(body ? { body, headers: { 'Content-Type': 'application/json' } } : {}),
            }, this.current, 8192, expected, this.disposed);
            let receipt: ScheduleReceipt;
            try {
                const value = object(raw, ['id', 'revision']);
                receipt = { id: uuid(value.id), revision: integer(value.revision, 1, Number.MAX_SAFE_INTEGER) };
                if (id && (operation === 'update' || operation === 'remove') && receipt.id !== id ||
                    id && operation === 'run' && receipt.id === id) throw new ProtocolError();
            } catch {
                throw new OperationError('outcome_unknown');
            }
            if (!this.current()) throw new OperationError('outcome_unknown');
            this.required = Math.max(this.required, receipt.revision);
            void this.refresh();
            return receipt;
        } finally {
            this.pending.delete(tag);
            if (this.current()) this.changed();
        }
    }

    create(draft: ScheduleDraft): Promise<ScheduleReceipt> { return this.mutate('new', 'create', undefined, draft); }
    update(id: UUID, draft: ScheduleDraft): Promise<ScheduleReceipt> { return this.mutate(id, 'update', id, draft); }
    remove(id: UUID): Promise<ScheduleReceipt> { return this.mutate(id, 'remove', id); }
    run(id: UUID): Promise<ScheduleReceipt> { return this.mutate(id, 'run', id); }
}
