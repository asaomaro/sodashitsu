/** Apply an already validated target before asynchronous server reconciliation. */
export function focusSelectedTarget(current:()=>boolean,apply:()=>void,edit:()=>Promise<unknown>,refresh:()=>Promise<void>,report:(error:unknown)=>void):void {
 if(!current())return;
 apply();
 void edit().then(async()=>{if(current())await refresh();}).catch(error=>{if(current())report(error);});
}
