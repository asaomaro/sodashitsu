import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';

export interface ForkPane {
  workspace_id: UUID;
  pane_id: UUID;
  run_id: UUID;
}

export interface ForkOperation {
  operation_id: UUID;
  child: ForkPane;
}

const unavailableReasons = [
  'no_session_id', 'bad_session_id', 'wrong_engine', 'no_agent', 'reported_agent_changed',
  'unsupported_shell', 'working_directory_unavailable', 'executable_unavailable',
  'name_unavailable',
] as const;
const failureReasons = [
  'detection_timeout', 'readiness_timeout', 'agent_changed', 'wrong_engine',
  'child_changed', 'authentication_lost', 'capacity', 'server_stopping',
] as const;
const noticeSkipReasons = [
  'unsafe_path', 'capacity', 'detection_timeout', 'readiness_timeout', 'agent_changed',
  'wrong_engine', 'child_changed', 'authority_lost', 'server_stopping', 'not_written',
] as const;
const gitInspectionReasons = [
  'not_git_repository', 'no_head', 'invalid_branch', 'branch_name_conflict', 'git_unavailable', 'git_read_failed',
] as const;
const gitCheckoutReasons = [
  ...gitInspectionReasons, 'changed', 'branch_exists', 'target_occupied', 'repository_busy',
] as const;

export type ForkUnavailableReason = typeof unavailableReasons[number];
export type ForkFailureReason = typeof failureReasons[number];
export type ForkGitReason = typeof gitCheckoutReasons[number];
type Unavailable = { status: 'unavailable'; reason: ForkUnavailableReason };

export type ForkEngine = 'claude' | 'codex' | 'muse' | 'copilot';
export type ForkPreview = { status: 'available'; engine: ForkEngine; session_head: string; preview_id: UUID } | Unavailable;
export type ForkLaunch = Unavailable
  | (ForkOperation & { status: 'launched' | 'shell_not_ready' })
  | { status: 'cancelled' | 'outcome_unknown'; operation_id: UUID; child: ForkPane | null };
export type ForkProgress = { status: 'detecting' | 'detected' | 'awaiting_input' | 'ready' }
  | { status: 'failed'; reason: ForkFailureReason };
export type ForkNoticeSkipReason = typeof noticeSkipReasons[number];
export type ForkNotice = { status: 'off' | 'waiting' | 'sent' | 'partial' | 'outcome_unknown' }
  | { status: 'skipped'; reason: ForkNoticeSkipReason };

export interface ForkCheckout {
  branch: string;
  branch_exists: boolean;
  target_occupied: boolean;
  target_path: string;
  checkout_revision: string;
}

export type ForkWorktreePreview =
  | { status: 'available'; session_head: string; preview_id: UUID; suggested_branch: string;
      repo_root: string; first_notice_available: boolean | null; dirty_count: number | null; checkout: ForkCheckout | null }
  | { status: 'unavailable'; reason: ForkUnavailableReason | typeof gitInspectionReasons[number] };

export type ForkWorktreeLaunch = Unavailable | { status: 'checkout_rejected'; reason: ForkGitReason }
  | { status: 'checkout_unconfirmed' | 'checkout_not_started'; operation_id: UUID; worktree_path: string }
  | { status: 'checkout_created'; operation_id: UUID; worktree_path: string; fork: ForkLaunch };

export function forkPane(value: unknown): ForkPane {
  const row = object(value, ['workspace_id', 'pane_id', 'run_id']);
  const pane = { workspace_id: uuid(row.workspace_id), pane_id: uuid(row.pane_id), run_id: uuid(row.run_id) };
  if (new Set(Object.values(pane)).size !== 3) throw new ProtocolError();
  return pane;
}

export function sameForkPane(left: ForkPane, right: ForkPane): boolean {
  return left.workspace_id === right.workspace_id && left.pane_id === right.pane_id && left.run_id === right.run_id;
}

function statusOf(value: unknown): unknown {
  return (value as { status?: unknown } | null)?.status;
}

function reasonOf<T extends string>(value: unknown, allowed: readonly T[]): T {
  const reason = allowed.find(item => item === value);
  if (reason === undefined) throw new ProtocolError();
  return reason;
}

function unavailable(value: unknown): Unavailable {
  const { reason } = object(value, ['status', 'reason']);
  return { status: 'unavailable', reason: reasonOf(reason, unavailableReasons) };
}

function forkSessionHead(value: unknown): string {
  const head = text(value, 8);
  if (!/^[0-9a-f]{8}$/.test(head)) throw new ProtocolError();
  return head;
}

export function forkPreview(value: unknown): ForkPreview {
  switch (statusOf(value)) {
    case 'unavailable': return unavailable(value);
    case 'available': {
      const row = object(value, ['status', 'engine', 'session_head', 'preview_id']);
      return { status: 'available', engine: reasonOf(row.engine, ['claude', 'codex', 'muse', 'copilot'] as const),
        session_head: forkSessionHead(row.session_head), preview_id: uuid(row.preview_id) };
    }
    default: throw new ProtocolError();
  }
}

export function forkLaunch(value: unknown, origin: ForkPane): ForkLaunch {
  return launch(value, origin);
}

function launch(value: unknown, origin: ForkPane, worktreeOperation?: UUID): ForkLaunch {
  const status = statusOf(value);
  if (status === 'unavailable') return unavailable(value);
  const row = object(value, ['status', 'operation_id', 'child']);
  const operation_id = uuid(row.operation_id);
  const child = row.child === null ? null : forkPane(row.child);
  const ids = [origin.workspace_id, origin.pane_id, origin.run_id, operation_id];
  if (worktreeOperation && worktreeOperation !== operation_id) throw new ProtocolError();
  if (child) {
    ids.push(child.pane_id, child.run_id);
    if (worktreeOperation) ids.push(child.workspace_id);
    else if (child.workspace_id !== origin.workspace_id) throw new ProtocolError();
  }
  if (new Set(ids).size !== ids.length) throw new ProtocolError();
  if (status === 'cancelled' || status === 'outcome_unknown') return { status, operation_id, child };
  if (child && (status === 'launched' || status === 'shell_not_ready')) return { status, operation_id, child };
  throw new ProtocolError();
}

export function worktreeBranch(value: unknown): string {
  const branch = text(value, 128);
  if (!branch || branch.startsWith('-') || branch.includes('\0')) throw new ProtocolError();
  return branch;
}

function worktreePath(value: unknown): string {
  const path = text(value);
  if (!path.startsWith('/') || path.includes('\0')) throw new ProtocolError();
  return path;
}

export function worktreeRevision(value: unknown): string {
  const revision = text(value, 43);
  if (!/^[A-Za-z0-9_-]{42}[AEIMQUYcgkosw048]$/.test(revision)) throw new ProtocolError();
  return revision;
}

export function forkWorktreePreview(value: unknown, branch?: string): ForkWorktreePreview {
  const status = statusOf(value);
  if (status === 'unavailable') {
    const { reason } = object(value, ['status', 'reason']);
    return { status, reason: reasonOf(reason, [...unavailableReasons, ...gitInspectionReasons]) };
  }
  if (status !== 'available') throw new ProtocolError();
  const row = object(value, ['status', 'session_head', 'preview_id', 'git', 'first_notice_available']);
  const git = object(row.git, ['repo_root', 'repo_name', 'suggested_branch', 'dirty_count',
    'branch_exists', 'target_occupied', 'target_path', 'checkout_revision']);
  const repo_root = worktreePath(git.repo_root);
  if (branch === undefined ? row.first_notice_available !== null : typeof row.first_notice_available !== 'boolean') throw new ProtocolError();
  const repoName = text(git.repo_name, 255);
  if (!repoName || repoName.includes('/') || repoName.includes('\0')) throw new ProtocolError();
  let checkout: ForkCheckout | null = null;
  if (branch === undefined) {
    if ([git.branch_exists, git.target_occupied, git.target_path, git.checkout_revision].some(item => item !== null)) {
      throw new ProtocolError();
    }
  } else {
    if (typeof git.branch_exists !== 'boolean' || typeof git.target_occupied !== 'boolean') throw new ProtocolError();
    checkout = { branch: worktreeBranch(branch), branch_exists: git.branch_exists, target_occupied: git.target_occupied,
      target_path: worktreePath(git.target_path), checkout_revision: worktreeRevision(git.checkout_revision) };
  }
  return { status, session_head: forkSessionHead(row.session_head), preview_id: uuid(row.preview_id),
    suggested_branch: worktreeBranch(git.suggested_branch), repo_root, first_notice_available: row.first_notice_available as boolean | null,
    dirty_count: git.dirty_count === null ? null : integer(git.dirty_count, 0, Number.MAX_SAFE_INTEGER), checkout };
}

export function forkWorktreeLaunch(value: unknown, origin: ForkPane, plannedPath: string): ForkWorktreeLaunch {
  const status = statusOf(value);
  if (status === 'unavailable') return unavailable(value);
  if (status === 'checkout_rejected') {
    const { reason } = object(value, ['status', 'reason']);
    return { status, reason: reasonOf(reason, gitCheckoutReasons) };
  }
  if (status !== 'checkout_unconfirmed' && status !== 'checkout_not_started' && status !== 'checkout_created') {
    throw new ProtocolError();
  }
  const fields = ['status', 'operation_id', 'worktree_path'];
  const row = object(value, status === 'checkout_created' ? [...fields, 'fork'] : fields);
  const operation_id = uuid(row.operation_id), worktree_path = worktreePath(row.worktree_path);
  if (Object.values(origin).includes(operation_id) || worktree_path !== plannedPath) throw new ProtocolError();
  if (status === 'checkout_created') return { status, operation_id, worktree_path, fork: launch(row.fork, origin, operation_id) };
  return { status, operation_id, worktree_path };
}

export function forkProgress(value: unknown, expected: ForkOperation): ForkProgress {
  const status = statusOf(value);
  const row = forkStatusRow(value, expected, status === 'failed');
  switch (status) {
    case 'detecting':
    case 'detected':
    case 'awaiting_input':
    case 'ready': return { status };
    case 'failed': return { status, reason: reasonOf(row.reason, failureReasons) };
    default: throw new ProtocolError();
  }
}

export function forkNotice(value: unknown, expected: ForkOperation): ForkNotice {
  const status = statusOf(value);
  const row = forkStatusRow(value, expected, status === 'skipped');
  switch (status) {
    case 'off':
    case 'waiting':
    case 'sent':
    case 'partial':
    case 'outcome_unknown': return { status };
    case 'skipped': return { status, reason: reasonOf(row.reason, noticeSkipReasons) };
    default: throw new ProtocolError();
  }
}

function forkStatusRow(value: unknown, expected: ForkOperation, hasReason: boolean) {
  const fields = ['status', 'operation_id', 'child'];
  const row = object(value, hasReason ? [...fields, 'reason'] : fields);
  if (uuid(row.operation_id) !== expected.operation_id || !sameForkPane(forkPane(row.child), expected.child)) {
    throw new ProtocolError();
  }
  return row;
}
