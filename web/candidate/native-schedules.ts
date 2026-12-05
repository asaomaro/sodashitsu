import type { ScheduleDraft as ViewDraft, ScheduledJob, ScheduledRun, ScheduleListResult } from '@sodashitsu/protocol';
import { OperationError, type Client } from '../src/client';
import { scheduleDraft, ScheduleController, type ScheduleDraft, type ScheduleDocument, type ScheduleJob, type ScheduleRun } from '../src/schedules';

const iso = (ms: number) => new Date(ms).toISOString();
const millis = (value: string): number => {
  const match=/^(\d{4})-(\d\d)-(\d\d)T(\d\d):(\d\d):(\d\d)(?:\.\d{1,3})?(?:Z|([+-])(\d\d):(\d\d))$/.exec(value);
  if (!match) throw new OperationError('invalid_input');
  const [,y,m,d,h,min,s,,offsetHour,offsetMinute]=match;
  const check=new Date(0); check.setUTCFullYear(Number(y),Number(m)-1,Number(d)); check.setUTCHours(Number(h),Number(min),Number(s),0);
  if (Number(y)<1 || check.getUTCFullYear()!==Number(y) || check.getUTCMonth()!==Number(m)-1 || check.getUTCDate()!==Number(d) ||
      Number(h)>23 || Number(min)>59 || Number(s)>59 || Number(offsetHour ?? 0)>23 || Number(offsetMinute ?? 0)>59) throw new OperationError('invalid_input');
  const parsed = Date.parse(value);
  if (!Number.isSafeInteger(parsed) || parsed < 0 || parsed > 253402300799999) throw new OperationError('invalid_input');
  return parsed;
};
export function fromView(draft: ViewDraft): ScheduleDraft {
  if (draft.action.type === 'reminder') throw new OperationError('unavailable');
  return scheduleDraft({ label:draft.label, enabled:draft.enabled, timeout_seconds:draft.timeoutSeconds,
    trigger:draft.trigger.type === 'once' ? {kind:'once',at_ms:millis(draft.trigger.at)} :
      {kind:'interval',start_ms:millis(draft.trigger.startAt),every_minutes:draft.trigger.everyMinutes},
    action:draft.action.type === 'agent' ? {kind:'agent',pane_id:draft.action.paneId,text:draft.action.text} :
      {kind:'command',workspace_id:draft.action.workspaceId,command:draft.action.command} });
}
function jobView(job: ScheduleJob): ScheduledJob {
  const {draft} = job;
  return { id:job.id, label:draft.label, enabled:draft.enabled, timeoutSeconds:draft.timeout_seconds,
    trigger:draft.trigger.kind === 'once' ? {type:'once',at:iso(draft.trigger.at_ms)} :
      {type:'interval',startAt:iso(draft.trigger.start_ms),everyMinutes:draft.trigger.every_minutes},
    action:draft.action.kind === 'agent' ? {type:'agent',paneId:draft.action.pane_id,text:draft.action.text} :
      {type:'command',workspaceId:draft.action.workspace_id,command:draft.action.command},
    nextRunAt:job.next_ms === null ? null : iso(job.next_ms), updatedAt:iso(job.updated_ms) };
}
function runView(run: ScheduleRun): ScheduledRun {
  const state = run.state, action = run.draft.action;
  return { id:run.id,jobId:run.job_id,label:run.draft.label,input:action.kind === 'agent' ? action.text : action.command,
    actionType:action.kind,startedAt:iso(run.started_ms),finishedAt:state.phase === 'running' ? null : iso(state.at_ms),
    status:state.phase === 'running' ? 'running' : state.kind,output:state.phase === 'running' ? '' : state.output,
    exitCode:state.phase === 'running' ? null : state.exit_code };
}
export function scheduleView(document: ScheduleDocument): ScheduleListResult {
  return {jobs:document.jobs.map(jobView),runs:document.runs.map(runView)};
}

/** One visible screen owns the existing revision watch and its HTTP operations. */
export class NativeSchedules {
  private controller: ScheduleController | null = null;
  constructor(private readonly client: Client) {}
  async open(changed: () => void): Promise<void> {
    this.close();
    const controller = new ScheduleController(this.client, () => { if (this.controller === controller) changed(); });
    this.controller = controller; await controller.start();
    if (this.controller !== controller) throw new OperationError('stale_connection');
    if (!controller.document) throw new OperationError(controller.error ?? 'unavailable');
  }
  close(): void { this.controller?.dispose(); this.controller = null; }
  private active(): ScheduleController {
    if (!this.controller) throw new OperationError('stale_connection');
    return this.controller;
  }
  async list(): Promise<ScheduleListResult> {
    const controller=this.active(); await controller.refresh();
    if (this.controller !== controller) throw new OperationError('stale_connection');
    if (!controller.document || controller.error) throw new OperationError(controller.error ?? 'unavailable');
    return scheduleView(controller.document);
  }
  async save(id: string | undefined, value: ViewDraft): Promise<ScheduledJob> {
    const controller=this.active(), draft=fromView(value);
    const receipt=id ? await controller.update(id,draft) : await controller.create(draft);
    await controller.refresh();
    if (this.controller !== controller || controller.error || !controller.document || controller.document.revision < receipt.revision) throw new OperationError('outcome_unknown');
    const job=controller.document.jobs.find(item=>item.id===receipt.id);
    if (!job || JSON.stringify(job.draft)!==JSON.stringify(draft)) throw new OperationError('outcome_unknown');
    return jobView(job);
  }
  async remove(id: string): Promise<void> {
    const controller=this.active(), receipt=await controller.remove(id); await controller.refresh();
    if (this.controller !== controller || controller.error || !controller.document || controller.document.revision < receipt.revision || controller.document.jobs.some(job=>job.id===id)) throw new OperationError('outcome_unknown');
  }
  async run(id: string): Promise<ScheduledRun> {
    const controller=this.active(), receipt=await controller.run(id); await controller.refresh();
    if (this.controller !== controller || controller.error || !controller.document || controller.document.revision < receipt.revision) throw new OperationError('outcome_unknown');
    const run=controller.document.runs.find(item=>item.id===receipt.id && item.job_id===id);
    if (!run) throw new OperationError('outcome_unknown');
    return runView(run);
  }
}
