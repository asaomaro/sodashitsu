import {Client,OperationError} from '../src/client';
import {agentKinds,type AgentTarget} from '../src/agent-observation';

/** Starts once; a written command is not considered an observed agent. */
export async function startNativeAgent(client:Client,pane:string,engine:string,name:string,owner:()=>boolean=()=>true,args:readonly string[]=[]):Promise<void> {
  const connection=client.connectionId, epoch=client.agentGeneration;
  const locate=()=>client.state?.snapshot.workspaces.find(workspace=>workspace.tabs.some(tab=>tab.panes.some(item=>item.id===pane&&item.content.kind==='terminal')));
  const workspace=locate();
  if(!connection||!workspace||!agentKinds.includes(engine as typeof agentKinds[number]))throw new OperationError('stale_connection');
  const current=()=>owner()&&client.connectionId===connection&&client.agentGeneration===epoch&&locate()?.id===workspace.id;
  const status=await client.observeArrangementPaneStatus(pane,current);
  if(!current()||status.status!=='running'||!status.run_id)throw new OperationError('target_changed');
  const target:AgentTarget={workspace_id:workspace.id,pane_id:pane,run_id:status.run_id};
  const receipt=await client.startAgent(target,engine,name,current,args);
  if(receipt.interrupt.expected_bytes===null && receipt.interrupt.write.outcome==='unwritten' &&
      receipt.command.expected_bytes===null && receipt.command.write.outcome==='unwritten')throw new OperationError('agent_pane_busy');
  if(receipt.command.write.outcome==='partial'||receipt.command.write.outcome==='unknown'||receipt.interrupt.write.outcome==='partial'||receipt.interrupt.write.outcome==='unknown')throw new OperationError('outcome_unknown');
  if(receipt.command.write.outcome!=='written')throw new OperationError('agent_start_unconfirmed');
  const deadline=Date.now()+30000;
  while(current()&&Date.now()<deadline){
    let observed;
    try {observed=await client.agentObserve(target);} catch { /* Observation can be unavailable while the process starts. */ }
    if(!current())throw new OperationError('outcome_unknown');
    let result;
    try {result=await client.agentStartNameStatus(target,receipt.operation_id,current);} catch {throw new OperationError('outcome_unknown');}
    if(result.status==='bound' && observed?.status==='observed' && observed.agent?.id===result.agent_id && observed.agent.kind===engine)return;
    if(result.status==='failed')throw new OperationError('agent_start_unconfirmed');
    await new Promise(resolve=>setTimeout(resolve,250));
  }
  throw new OperationError('outcome_unknown');
}
