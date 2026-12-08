import type { NodeKey } from '@sodashitsu/protocol';
import type { Client } from '../src/client';
import type { GraphLimitNotice } from '../src/graph-limit-notice';

type Endpoints = {from:NodeKey;to:NodeKey};
/** A late name lookup never publishes an event from a retired connection. */
export async function deliverGraphLimit(client:Client,owner:string,notice:GraphLimitNotice,allowed:()=>boolean,
  known:()=>Endpoints|undefined,notify:(id:string,limit:number,endpoints?:Endpoints)=>void):Promise<void> {
  const key=(value:string):NodeKey=>value.includes(':')?value as NodeKey:`local:${value}`;
  const current=()=>client.connectionId===owner&&allowed();
  if(!current())return;
  const existing=known();if(existing){notify(notice.link,notice.limit,existing);return;}
  try {
    const settings=await client.graphLinkSettings(current);
    if(!current())return;
    const link=settings.links.find(item=>item.id===notice.link);
    notify(notice.link,notice.limit,link?{from:key(link.from),to:key(link.to)}:undefined);
  } catch {if(current())notify(notice.link,notice.limit);}
}
