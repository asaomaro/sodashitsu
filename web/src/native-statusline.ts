// Strict native integration status and mutation receipts.
import { object, ProtocolError } from './protocol';

type Cli='detected'|'not_detected'|'unknown';
type Hook='installed'|'needs_update'|'not_installed'|'unknown';
type Wrap='none'|'installed'|'detached'|'invalid'|'unsupported';
type Outcome='committed'|'unchanged'|'partial'|'outcome_unknown';
export interface NativeIntegrationStatus {agents:Record<'claude'|'codex'|'copilot'|'agy'|'muse'|'grok'|'cursor',{cli:Cli;hook:Hook}>;status_line:Wrap}
const choice=<T extends string>(value:unknown,allowed:readonly T[]):T=>{if(typeof value!=='string'||!allowed.includes(value as T))throw new ProtocolError();return value as T;};
export function decodeIntegrationStatus(value:unknown):NativeIntegrationStatus {
  const root=object(value,['agents','status_line']),agents=object(root.agents,['claude','codex','copilot','agy','muse','grok','cursor']);
  const one=(input:unknown)=>{const item=object(input,['cli','hook']);return {cli:choice(item.cli,['detected','not_detected','unknown'] as const),hook:choice(item.hook,['installed','needs_update','not_installed','unknown'] as const)};};
  return {agents:{claude:one(agents.claude),codex:one(agents.codex),copilot:one(agents.copilot),agy:one(agents.agy),muse:one(agents.muse),grok:one(agents.grok),cursor:one(agents.cursor)},status_line:choice(root.status_line,['none','installed','detached','invalid','unsupported'] as const)};
}
export function decodeMutation(value:unknown):Outcome {return choice(object(value,['outcome']).outcome,['committed','unchanged','partial','outcome_unknown'] as const);}

// A native `unknown` is null,
// not false. Providers absent from the native response are likewise null.
export function projectStatus(value:NativeIntegrationStatus) {
  const one=(item:{cli:Cli;hook:Hook})=>({cliDetected:item.cli==='unknown'?null:(item.cli==='detected'),installed:item.hook==='unknown'?null:(item.hook==='installed'||item.hook==='needs_update'),needsUpdate:item.hook==='unknown'?null:(item.hook==='needs_update')});
  const unavailable=()=>({cliDetected:null,installed:null,needsUpdate:null});
  return {autoResumeEnabled:null,hooksMutable:false,mutableHooks:['claude' as const,'codex' as const,'copilot' as const,'agy' as const,'muse' as const,'grok' as const,'cursor' as const],agents:{claude:one(value.agents.claude),codex:one(value.agents.codex),copilot:one(value.agents.copilot),cursor:one(value.agents.cursor),devin:unavailable(),droid:unavailable(),grok:one(value.agents.grok),qwen:unavailable(),qodercli:unavailable(),bob:unavailable(),agy:one(value.agents.agy),muse:one(value.agents.muse)},statusLine:{state:value.status_line}};
}
