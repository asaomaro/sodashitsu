import { object, ProtocolError, uuid } from './protocol';

export const WEB_FIELDS = ['theme','themeLight','themeDark','themeAuto','buttonTheme','uiStyle','themeOverrides',
  'statusSymbols','keyboardLockInFullscreen','viewTitleVisible','paneAgentNameVisible','paneOuterBorders','paneGaps',
  'tabBarAlways','paneFrameThickness','paneBorders','tabBarPosition','tabBarRight','tabBarRightSeparator','keys',
  'sidebarRows','workspaceSort','agentSort','ungroupedCollapsed','collapsedAutoGroups','scrollback','newCwdPolicy',
  'newCwdPath','displayPanelInitial','displayPanelDock','displayBandEdge','notify','notifyHintPending','notifyHintDone','onboarding'] as const;
export type WebField = typeof WEB_FIELDS[number];
export interface WebValues {
  theme?: string; themeLight?: string; themeDark?: string; themeAuto?: boolean; buttonTheme?: string; uiStyle?: string;
  themeOverrides?: Record<string, unknown>; statusSymbols?: boolean; keyboardLockInFullscreen?: boolean;
  viewTitleVisible?: boolean; paneAgentNameVisible?: boolean; paneOuterBorders?: boolean; paneGaps?: boolean;
  tabBarAlways?: boolean; paneFrameThickness?: string; paneBorders?: string; tabBarPosition?: string;
  tabBarRight?: unknown[]; tabBarRightSeparator?: string; keys?: Record<string, unknown>; sidebarRows?: Record<string, unknown>;
  workspaceSort?: string; agentSort?: string; ungroupedCollapsed?: boolean; collapsedAutoGroups?: string[];
  scrollback?: 'auto' | number; newCwdPolicy?: string; newCwdPath?: string; displayPanelInitial?: string;
  displayPanelDock?: string; displayBandEdge?: string; notify?: Record<string, boolean>;
  notifyHintPending?: boolean; notifyHintDone?: boolean; onboarding?: false;
}
export interface WebPreferences { revision: string | null; values: WebValues }
export interface WebPatch { expected_revision: string | null; set: WebValues; reset: WebField[] }
const fields = new Set<string>(WEB_FIELDS);
const booleans = new Set(['themeAuto','statusSymbols','keyboardLockInFullscreen','viewTitleVisible','paneAgentNameVisible',
  'paneOuterBorders','paneGaps','tabBarAlways','ungroupedCollapsed','notifyHintPending','notifyHintDone']);
const strings = new Set(['theme','themeLight','themeDark','buttonTheme','uiStyle','paneFrameThickness','paneBorders',
  'tabBarPosition','tabBarRightSeparator','workspaceSort','agentSort','newCwdPolicy','newCwdPath','displayPanelInitial',
  'displayPanelDock','displayBandEdge']);
export function isWebField(key: string): key is WebField { return fields.has(key); }
function bounded(value: unknown, depth = 0, count = { value: 0 }): boolean {
  if (++count.value > 4096 || depth > 12) return false;
  if (value === null || typeof value === 'boolean' || typeof value === 'string') return true;
  if (typeof value === 'number') return Number.isFinite(value);
  if (Array.isArray(value)) return value.every(item => bounded(item, depth + 1, count));
  return typeof value === 'object' && Object.values(value as Record<string, unknown>).every(item => bounded(item, depth + 1, count));
}
function validValue(key: string, value: unknown): boolean {
  if (booleans.has(key)) return typeof value === 'boolean';
  if (strings.has(key)) return typeof value === 'string';
  if (key === 'onboarding') return value === false;
  if (key === 'scrollback') return value === 'auto' || Number.isInteger(value) && (value as number) >= 0 && (value as number) <= 10000;
  if (key === 'tabBarRight') return Array.isArray(value);
  if (key === 'collapsedAutoGroups') return Array.isArray(value) && value.every(item => typeof item === 'string');
  return !!value && typeof value === 'object' && !Array.isArray(value);
}
export function webPreferences(value: unknown): WebPreferences {
  const o = object(value, ['revision', 'values']);
  const revision = o.revision === null ? null : uuid(o.revision);
  if (!o.values || typeof o.values !== 'object' || Array.isArray(o.values)) throw new ProtocolError();
  const values = o.values as Record<string, unknown>;
  if (!bounded(values) || Object.entries(values).some(([key, item]) => !isWebField(key) || !validValue(key, item))) throw new ProtocolError();
  if (new TextEncoder().encode(JSON.stringify(values)).length > 256 * 1024) throw new ProtocolError();
  return { revision, values: values as WebValues };
}
