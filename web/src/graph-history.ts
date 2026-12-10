import { integer, object, ProtocolError, sequence, text, uuid, type UUID } from './protocol';

const perLink = 50;
const previewCharacters = 200;
const previewBytes = 4 * previewCharacters;
const latestDate = 8_640_000_000_000_000;
const eventBytes = 4096;

export const graphRunLabels = {
  sent: '送信済み',
  waiting: '待機',
  skipped: '見送り',
  failed: '失敗',
} as const;

export const graphReasonLabels = {
  paused: '一時停止中',
  limit: '回数上限に到達',
  source_changed: '元の実行または完了回が変わりました',
  target_changed: '先の実行が変わりました',
  target_absent: '先の担当を確認できません',
  machine_unavailable: '別のマシンに接続できません',
  blocked: '先が承認待ち',
  busy: '先が作業中',
  busy_timeout: '先を待つ期限に到達',
  resolved: '承認待ちが解消',
  policy_changed: '線の設定が変わりました',
  cancelled: '待機を取り消しました',
  revoked: '書込み資格を確認できません',
  reservation_failed: '使用枠の保存に失敗',
  reservation_unknown: '使用枠の保存結果が不明',
  unwritten: '端末に書き込めませんでした',
  partial: '部分配送',
  write_unknown: '書込み結果が不明',
} as const;

type GraphRunResult = keyof typeof graphRunLabels;
type GraphRunReason = keyof typeof graphReasonLabels;
export type GraphRun = { atMs: number } & (
  | { result: 'sent'; preview: string }
  | { result: 'waiting' }
  | { result: 'skipped' | 'failed'; reason: GraphRunReason }
);

export type GraphRunUpdate =
  | { kind: 'fired'; link: UUID; run: GraphRun }
  | { kind: 'gap' | 'ready' | 'unavailable' | 'authentication_required' };

export interface GraphHistoryScope {
  readonly generation: number;
  readonly blocked: boolean;
  readonly recovered: number;
  readonly changes: ReadonlyMap<UUID, number>;
  includes(link: UUID): boolean;
}

type GraphRunPacket =
  | { kind: 'fired'; subscription: UUID; sequence: bigint; link: UUID; run: GraphRun }
  | { kind: 'gap'; subscription: UUID };

function checkedRun(raw: unknown): { link: UUID; run: GraphRun } {
  const base = ['link_id', 'at_ms', 'result'];
  const result = (raw as { result?: GraphRunResult } | null)?.result;
  const fields = result === 'sent' ? [...base, 'text']
    : result === 'skipped' || result === 'failed' ? [...base, 'reason'] : base;
  const row = object(raw, fields);
  const link = uuid(row.link_id);
  const atMs = integer(row.at_ms, 0, latestDate);
  switch (result) {
    case 'sent': {
      const preview = text(row.text, previewBytes);
      if ([...preview].length > previewCharacters) throw new ProtocolError();
      return { link, run: { result, atMs, preview } };
    }
    case 'waiting':
      return { link, run: { result, atMs } };
    case 'failed':
    case 'skipped':
      if (typeof row.reason !== 'string' || !Object.hasOwn(graphReasonLabels, row.reason)) throw new ProtocolError();
      return { link, run: { result, atMs, reason: row.reason as GraphRunReason } };
    default:
      throw new ProtocolError();
  }
}

export function graphHistory(value: unknown, link: UUID): GraphRun[] {
  const { runs } = object(value, ['runs']);
  if (!Array.isArray(runs) || runs.length > perLink) throw new ProtocolError();
  let latest = latestDate;
  return runs.map((raw): GraphRun => {
    const parsed = checkedRun(raw);
    if (parsed.link !== link || parsed.run.atMs > latest) throw new ProtocolError();
    latest = parsed.run.atMs;
    return parsed.run;
  });
}

export function graphHistoryAll(value: unknown): {link: UUID; run: GraphRun}[] {
  const {runs}=object(value,['runs']);
  if (!Array.isArray(runs) || runs.length>6400) throw new ProtocolError();
  let latest=latestDate; const counts=new Map<UUID,number>();
  return runs.map(raw=>{
    const entry=checkedRun(raw), count=(counts.get(entry.link)??0)+1;
    if (count>perLink || entry.run.atMs>latest) throw new ProtocolError();
    counts.set(entry.link,count); latest=entry.run.atMs; return entry;
  });
}

export function graphRunPacket(value: unknown, wireBytes: number): GraphRunPacket | null {
  const event = (value as { event?: unknown } | null)?.event;
  if (event !== 'graph_fired' && event !== 'graph_history_gap') return null;
  if (wireBytes > eventBytes) throw new ProtocolError();
  if (event === 'graph_history_gap') {
    const row = object(value, ['event', 'subscription_id']);
    return { kind: 'gap', subscription: uuid(row.subscription_id) };
  }
  const row = object(value, ['event', 'subscription_id', 'sequence', 'run']);
  const number = row.sequence === '0' ? 0n : BigInt(sequence(row.sequence));
  return {
    kind: 'fired',
    subscription: uuid(row.subscription_id),
    sequence: number,
    ...checkedRun(row.run),
  };
}
