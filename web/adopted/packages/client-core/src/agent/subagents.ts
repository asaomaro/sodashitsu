import type { AgentInfo, SubagentInfo } from "@sodashitsu/protocol";

/**
 * エージェントが動かしているサブエージェントの表示に使う共有の部品（20261004-subagent-display）。web・tui が同じ文言・同じ引き方を使う。
 */

/** どのエージェントか。pane の ID はマシンをまたいで衝突するので、マシンと一緒に持つ（手元は `local`）。 */
export interface SubagentTarget {
  machineId: string;
  paneId: string;
}

/**
 * `{machineId, paneId}` からエージェントの情報を引く関数の型。実体は画面ごとに作る（web は選んでいるマシンなら session のストア、
 * そうでなければ別のマシンの要約から。tui は今の接続の model から）。居なければ undefined。
 */
export type AgentLookup = (target: SubagentTarget) => AgentInfo | undefined;

/**
 * 経過時間の文言。`startedAt`（サーバの時計）と画面の時計の差なので、時計がずれて負になれば 0 秒にする。
 * 60 秒未満は秒、60 分未満は分、それ以上は時間（切り捨て）。
 */
export function formatSubagentElapsed(startedAt: number, now: number): string {
  const seconds = Math.max(0, Math.floor((now - startedAt) / 1000));
  if (seconds < 60) return `${seconds}秒`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes}分`;
  return `${Math.floor(minutes / 60)}時間`;
}

/** 一覧に出しきれない（`items` は先頭 64 件まで）件数。 */
export function subagentsHiddenCount(subagents: NonNullable<AgentInfo["subagents"]>): number {
  return Math.max(0, subagents.count - subagents.items.length);
}

/** 一覧の末尾の「ほか n 件」。出しきれていれば文言、そうでなければ null。 */
export function subagentsMoreLabel(subagents: NonNullable<AgentInfo["subagents"]>): string | null {
  const hidden = subagentsHiddenCount(subagents);
  return hidden > 0 ? `ほか ${hidden} 件${subagents.countIncomplete ? "以上" : ""}` : subagents.countIncomplete ? "件数は不完全です" : subagents.listTruncated ? "一覧の一部を表示しています" : null;
}

/** Missing state is the existing working-only contract; an unknown state is never active. */
export function subagentStateLabel(item: Pick<SubagentInfo,"state">):string {
  return item.state===undefined||item.state==="working"?"実行中":item.state==="idle"?"待機中":"状態不明";
}
export function subagentCountLabel(subagents:AgentInfo["subagents"]):string {
  return subagents?`サブエージェント ${subagents.count}件${subagents.countIncomplete ? "以上（件数は不完全）" : ""}`:"サブエージェントの状況は未取得";
}
export function subagentEmptyLabel(subagents:AgentInfo["subagents"]):string {
  return !subagents?"サブエージェントの状況は未取得です":subagents.countIncomplete && subagents.count===0?"件数は不完全です":subagents.count>0?"サブエージェントの個別情報は未取得です":subagents.countBasis==="alive"?"サブエージェントはありません":"実行中のサブエージェントはありません";
}
