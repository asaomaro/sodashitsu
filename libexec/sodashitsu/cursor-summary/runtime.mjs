const MAX_STREAM = 512 * 1024;
const MAX_TEXT = 128 * 1024;
const bytes = value => Buffer.byteLength(JSON.stringify(value), 'utf8');
const validKey = value => typeof value === 'string' && value.trim().length > 0 && Buffer.byteLength(value) <= 16384 && !/[\r\n\0]/.test(value);
const denied = event => {
  if (!event || typeof event !== 'object') return false;
  if (['tool_call', 'task', 'request'].includes(event.type)) return true;
  if (event.type === 'system' && Array.isArray(event.tools) && event.tools.length) return true;
  if (event.type === 'assistant' && Array.isArray(event.message?.content) && event.message.content.some(item => item?.type === 'tool_use')) return true;
  return false;
};
class Stop extends Error { constructor(reason) { super(reason); this.reason = reason; } }
export async function summarize(sdk, input, signal) {
  let run, agent, closing;
  const close = () => { if (!agent || closing) return; try { closing = Promise.resolve(agent.close()).catch(()=>{}); } catch { closing = Promise.resolve(); } };
  const cancel = () => { try { Promise.resolve(run?.cancel()).catch(()=>{}); } catch {} close(); };
  signal.addEventListener('abort', cancel, { once:true });
  try {
    if (signal.aborted) throw new Stop('cancelled');
    let key = input.apiKey;
    if (key === undefined) {
      if (!input.sdkAuthPath) throw new Stop('unavailable');
      let credentials;
      try { credentials = await new sdk.FileCredentialStore(input.sdkAuthPath).load(); } catch { throw new Stop('unavailable'); }
      if (signal.aborted) throw new Stop('cancelled');
      if (!credentials || credentials.backendUrl !== 'https://api2.cursor.sh' || (credentials.apiKeyExpiresAtMs != null && (!Number.isFinite(credentials.apiKeyExpiresAtMs) || credentials.apiKeyExpiresAtMs <= Date.now()))) throw new Stop('unavailable');
      key = credentials.apiKey;
    }
    if (!validKey(key)) throw new Stop('unavailable');
    agent = await sdk.Agent.create({apiKey:key,model:{id:input.model},tools:[],disallowedTools:['mcp','task'],mcpServers:{},agents:{},local:{cwd:input.cwd,settingSources:[],customTools:{},store:new sdk.JsonlLocalAgentStore(input.store),fs:sdk.tempFs(),reportedWorkspacePath:'/repo',enableAgentRetries:false}});
    if (signal.aborted) throw new Stop('cancelled');
    run = await agent.send(input.prompt);
    if (signal.aborted) { cancel(); throw new Stop('cancelled'); }
    let size = 0;
    for await (const event of run.stream()) {
      if (signal.aborted) throw new Stop('cancelled');
      size += bytes(event); if (size > MAX_STREAM) throw new Stop('limit');
      if (denied(event)) { cancel(); throw new Stop('tool'); }
    }
    const result = await run.wait();
    if (signal.aborted) throw new Stop('cancelled');
    size += bytes(result); if (size > MAX_STREAM) throw new Stop('limit');
    if (result?.status !== 'finished' || typeof result.result !== 'string' || !result.result.trim()) throw new Stop('failed');
    if (Buffer.byteLength(result.result, 'utf8') > MAX_TEXT) throw new Stop('limit');
    return {ok:true,text:result.result};
  } catch (error) {
    cancel();
    return {ok:false,reason:signal.aborted?'cancelled':error instanceof Stop?error.reason:'failed'};
  } finally {
    signal.removeEventListener('abort', cancel);
    if (signal.aborted) cancel();
    close();
    await closing;
  }
}
