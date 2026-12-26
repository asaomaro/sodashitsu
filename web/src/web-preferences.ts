import { object, ProtocolError, uuid } from './protocol';

export const WEB_FIELDS = ['theme','themeLight','themeDark','themeAuto','buttonTheme','uiStyle','themeOverrides',
  'statusSymbols','keyboardLockInFullscreen','viewTitleVisible','paneAgentNameVisible','paneOuterBorders','paneGaps',
  'tabBarAlways','paneFrameThickness','paneBorders','tabBarPosition','tabBarRight','tabBarRightSeparator','keys',
  'sidebarRows','workspaceSort','agentSort','ungroupedCollapsed','collapsedAutoGroups','scrollback','newCwdPolicy',
  'newCwdPath','shellCwdTracking','agentActionSettings','agentHeaderActions','statuslineSettings','systemFooterSettings','workViewButtonVisible','connectionViewButtonVisible','tui','displayPanelInitial','displayPanelDock','displayBandEdge','notify','notifyHintPending','notifyHintDone','onboarding','viewerTabs'] as const;
export type WebField = typeof WEB_FIELDS[number];
export interface ViewerTabPreference {
  id:string; machineId:string; workspaceId:string; kind:'web-preview'|'desktop'|'vscode'; label:string;
}
export interface WebValues {
  theme?: string; themeLight?: string; themeDark?: string; themeAuto?: boolean; buttonTheme?: string; uiStyle?: string;
  themeOverrides?: Record<string, unknown>; statusSymbols?: boolean; keyboardLockInFullscreen?: boolean;
  viewTitleVisible?: boolean; paneAgentNameVisible?: boolean; paneOuterBorders?: boolean; paneGaps?: boolean;
  tabBarAlways?: boolean; paneFrameThickness?: string; paneBorders?: string; tabBarPosition?: string;
  tabBarRight?: unknown[]; tabBarRightSeparator?: string; keys?: Record<string, unknown>; sidebarRows?: Record<string, unknown>;
  workspaceSort?: string; agentSort?: string; ungroupedCollapsed?: boolean; collapsedAutoGroups?: string[];
  scrollback?: 'auto' | number; newCwdPolicy?: string; newCwdPath?: string; shellCwdTracking?: boolean;
  agentActionSettings?: Record<string, unknown>; agentHeaderActions?: string[]; statuslineSettings?: Record<string, unknown>;
  systemFooterSettings?: Record<string, unknown>; workViewButtonVisible?: boolean; connectionViewButtonVisible?: boolean;
  tui?: Record<string, unknown>;
  displayPanelInitial?: string;
  displayPanelDock?: string; displayBandEdge?: string; notify?: Record<string, boolean>;
  notifyHintPending?: boolean; notifyHintDone?: boolean; onboarding?: false; viewerTabs?: ViewerTabPreference[];
}
export interface WebPreferences { revision: string | null; values: WebValues }
export interface WebPatch { expected_revision: string | null; set: WebValues; reset: WebField[] }
const fields = new Set<string>(WEB_FIELDS);
const booleans = new Set(['themeAuto','statusSymbols','keyboardLockInFullscreen','viewTitleVisible','paneAgentNameVisible',
  'paneOuterBorders','paneGaps','tabBarAlways','ungroupedCollapsed','shellCwdTracking','workViewButtonVisible','connectionViewButtonVisible','notifyHintPending','notifyHintDone']);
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
function validViewerTabs(value:unknown):boolean {
  if(!Array.isArray(value)||value.length>128)return false;
  const ids=new Set<string>();
  try {
    for(const item of value){
      const row=object(item,['id','machineId','workspaceId','kind','label']);
      const id=uuid(row.id);uuid(row.workspaceId);if(row.machineId!=='local')uuid(row.machineId);
      if(ids.has(id))return false;ids.add(id);
      if(row.kind!=='web-preview'&&row.kind!=='desktop'&&row.kind!=='vscode')return false;
      if(typeof row.label!=='string'||row.label.length>120||!row.label.trim()||/[\u0000-\u001f\u007f-\u009f]/u.test(row.label)||
        [...row.label].some(c=>{const n=c.codePointAt(0)!;return n>=0xd800&&n<=0xdfff;}))return false;
    }
    return true;
  } catch {return false;}
}
function validValue(key: string, value: unknown): boolean {
  if (booleans.has(key)) return typeof value === 'boolean';
  if (strings.has(key)) return typeof value === 'string';
  if (key === 'viewerTabs') return validViewerTabs(value);
  if (key === 'onboarding') return value === false;
  if (key === 'scrollback') return value === 'auto' || Number.isInteger(value) && (value as number) >= 0 && (value as number) <= 100_000;
  if (key === 'tabBarRight') return Array.isArray(value);
  if (key === 'agentHeaderActions') return Array.isArray(value) && value.every(item => typeof item === 'string');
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
