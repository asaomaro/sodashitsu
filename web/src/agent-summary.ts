import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';
import { reportIdentity, type ReportRef } from './session-tools';

export type SummaryEngine = 'claude' | 'codex' | 'muse' | 'agy' | 'copilot' | 'grok' | 'cursor';
export interface SummaryPane { workspace_id: UUID; pane_id: UUID; run_id: UUID }
export type ConversationSource = Pick<ReportRef, 'kind' | 'session_id'>;
export interface SummarySettings { kind: SummaryEngine; model: string; effort: string }
export interface SavedSummarySettings extends SummarySettings { notification_summary: boolean; auto_update: boolean }
export interface SummarySettingsSnapshot { revision: UUID | null; settings: SavedSummarySettings | null }
export interface SummaryModel { id: string; label: string; efforts: string[] }
export interface SummaryCatalog {
  kind: SummaryEngine;
  source: 'cli' | 'local-cache' | 'reference' | 'unavailable';
  checked_at_ms: number;
  models: SummaryModel[];
}
export interface ConversationSummary extends SummarySettings {
  source_kind: ReportRef['kind'];
  source_session_id: string;
  session_id: string | null;
  text: string;
  updated_at_ms: number;
  stale: boolean;
  partial: boolean;
}

export const summaryEfforts: Readonly<Record<SummaryEngine, readonly string[]>> = {
  claude: ['low', 'medium', 'high', 'xhigh', 'max'],
  codex: ['none', 'minimal', 'low', 'medium', 'high', 'xhigh', 'max', 'ultra'],
  muse: ['none', 'minimal', 'low', 'medium', 'high', 'xhigh', 'max', 'ultra'],
  agy: ['low', 'medium', 'high', 'xhigh', 'max'],
  copilot: ['none', 'minimal', 'low', 'medium', 'high', 'xhigh', 'max'],
  grok: ['none', 'minimal', 'low', 'medium', 'high', 'xhigh', 'max'],
  cursor: [],
};

export function summaryEngine(value: unknown): SummaryEngine {
  if (value !== 'claude' && value !== 'codex' && value !== 'muse' && value !== 'agy' &&
      value !== 'copilot' && value !== 'grok' && value !== 'cursor') throw new ProtocolError();
  return value;
}

export function summaryPane(value: SummaryPane): SummaryPane {
  const row = object(value, ['workspace_id', 'pane_id', 'run_id']);
  return { workspace_id: uuid(row.workspace_id), pane_id: uuid(row.pane_id), run_id: uuid(row.run_id) };
}

function session(value: unknown): string {
  const id = text(value, 128);
  if (id.length === 0 || /[^A-Za-z0-9_-]/.test(id)) throw new ProtocolError();
  return id;
}

function candidate(value: unknown): string {
  const id = text(value, 200);
  if (id && (!/^[A-Za-z0-9]/.test(id) || /[^A-Za-z0-9._:/@+\-]/.test(id))) throw new ProtocolError();
  return id;
}

function effort(value: unknown, kind: SummaryEngine): string {
  const level = text(value, 32);
  if (level && !summaryEfforts[kind].includes(level)) throw new ProtocolError();
  return level;
}

export function summarySettings(value: unknown): SummarySettings {
  const row = object(value, ['kind', 'model', 'effort']);
  const kind = summaryEngine(row.kind);
  const model = candidate(row.model);
  return { kind, model, effort: effort(row.effort, kind) };
}

export function summarySettingsSnapshot(value: unknown): SummarySettingsSnapshot {
  const row = object(value, ['revision', 'settings']);
  const revision = row.revision === null ? null : uuid(row.revision);
  if (row.settings === null) {
    return { revision, settings: null };
  }
  if (revision === null) throw new ProtocolError();
  const settings = savedSummarySettings(row.settings);
  return { revision, settings };
}

export function savedSummarySettings(value: unknown): SavedSummarySettings {
  const row = object(value, ['kind', 'model', 'effort', 'notification_summary', 'auto_update']);
  if (typeof row.notification_summary !== 'boolean' || typeof row.auto_update !== 'boolean') throw new ProtocolError();
  return { ...summarySettings({ kind: row.kind, model: row.model, effort: row.effort }),
    notification_summary: row.notification_summary, auto_update: row.auto_update };
}

export function summarySettingsChanged(value: unknown): SummarySettingsSnapshot | undefined {
  const input = value as { event?: unknown } | null;
  if (input?.event !== 'agent_summary_settings_changed') return;
  const row = object(value, ['event', 'revision', 'settings']);
  return summarySettingsSnapshot({ revision: row.revision, settings: row.settings });
}

export function conversationSource(value: unknown): ConversationSource {
  return reportIdentity(value);
}

export function summarySubscription(value: unknown, expected: UUID): ConversationSource | null {
  const row = object(value, ['subscription_id', 'source']);
  if (uuid(row.subscription_id) !== expected) throw new ProtocolError();
  return row.source === null ? null : conversationSource(row.source);
}

export function summarySourceChanged(value: unknown): UUID | undefined {
  const input = value as { event?: unknown } | null;
  if (input?.event !== 'agent_conversation_source_changed') return;
  return uuid(object(value, ['event', 'subscription_id']).subscription_id);
}

export function conversationSummary(value: unknown, source: ConversationSource): ConversationSummary {
  const row = object(value, ['source_kind', 'source_session_id', 'kind', 'model', 'effort', 'session_id',
    'text', 'updated_at_ms', 'stale', 'partial']);
  const {kind:sourceKind, session_id:sourceSession} = reportIdentity({kind:row.source_kind,session_id:row.source_session_id});
  if (sourceKind !== source.kind || sourceSession !== source.session_id ||
      typeof row.stale !== 'boolean' || typeof row.partial !== 'boolean') throw new ProtocolError();
  const settings = summarySettings({ kind: row.kind, model: row.model, effort: row.effort });
  if (settings.kind !== 'claude' && settings.kind !== 'codex' && row.session_id !== null) throw new ProtocolError();
  return {
    ...settings,
    source_kind: sourceKind, source_session_id: sourceSession,
    session_id: row.session_id === null ? null : session(row.session_id),
    text: text(row.text, 128 * 1024), updated_at_ms: integer(row.updated_at_ms, 0, Number.MAX_SAFE_INTEGER),
    stale: row.stale, partial: row.partial,
  };
}

export function summaryCatalog(value: unknown, engine: SummaryEngine): SummaryCatalog {
  const row = object(value, ['kind', 'source', 'checked_at_ms', 'models']);
  const kind = summaryEngine(row.kind);
  const { source } = row;
  if (kind !== engine || (source !== 'cli' && source !== 'local-cache' && source !== 'reference' && source !== 'unavailable') ||
      source === 'local-cache' && kind !== 'codex' || source === 'reference' && kind !== 'copilot' ||
      !Array.isArray(row.models) || row.models.length > 512 || source === 'unavailable' && row.models.length) {
    throw new ProtocolError();
  }
  const seen = new Set<string>();
  const models = row.models.map((value: unknown) => {
    const model = object(value, ['id', 'label', 'efforts']), id = candidate(model.id);
    if (!id || seen.has(id) || !Array.isArray(model.efforts) || model.efforts.length > summaryEfforts[kind].length) {
      throw new ProtocolError();
    }
    seen.add(id);
    const efforts = model.efforts.map((value: unknown) => effort(value, kind));
    if (efforts.includes('') || new Set(efforts).size !== efforts.length) throw new ProtocolError();
    return { id, label: text(model.label, 800), efforts };
  });
  return { kind, source, checked_at_ms: integer(row.checked_at_ms, 0, Number.MAX_SAFE_INTEGER), models };
}
