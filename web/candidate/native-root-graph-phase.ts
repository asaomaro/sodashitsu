/** Root graph watch belongs to the visible graph while a remote machine is selected. */
export function rootGraphPhase(ready:boolean,remote:boolean,visible:boolean,graphVisible:boolean,
 port:{startGraph():void;stopGraph():void}|null,retire:()=>void,load:()=>void):void {
 if(!ready){port?.stopGraph();if(remote)retire();return;}
 if(remote&&visible&&graphVisible&&port){port.startGraph();load();}
}
