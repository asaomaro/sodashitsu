import {createApp} from 'vue';
import App from '../../src/App.vue';
import {emptyDocument} from '../fixtures';

const id=(n:number)=>`70000000-7000-4000-8000-${String(n).padStart(12,'0')}`;
const [runtime,revision,machine,generation,peer,scope]=[1,2,3,4,5,6].map(id);
let connection=id(7), git=true, gitCalls=0;
const sockets:FakeSocket[]=[];
const catalog=()=>({runtime_id:runtime,revision,machines:[{id:machine,label:'remote',target:'host',remote_state_dir:'/tmp/test',enabled:true,profile_generation:generation,status:'online',connection_id:connection,peer_instance_id:peer,error:null,last_response_ms:null}]});
const grant=()=>({scope_id:scope,runtime_id:runtime,machine_id:machine,profile_generation:generation,connection_id:connection,peer_instance_id:peer,capabilities:['workspace-v1','terminal-v1','files-read-v1',...(git?['git-read-v1']:[])]});
class FakeSocket {
 readyState=1;onmessage:((event:MessageEvent)=>void)|null=null;onclose:((event:CloseEvent)=>void)|null=null;onerror=null;
 constructor(){sockets.push(this);if(!((globalThis as any).holdMachineMonitor&&sockets.length===2))queueMicrotask(()=>this.frame({event:'welcome',connection_id:id(20)}));}
 frame(value:unknown){this.onmessage?.(new MessageEvent('message',{data:JSON.stringify(value)}));}
 send(raw:string){const {id:request,method}=JSON.parse(raw);queueMicrotask(()=>{const result=method==='state_read'?emptyDocument():method==='question_subscribe'?{questions:[]}:method==='display_subscribe'?{subscription:id(30)}:method==='agent_summary_settings_get'?{revision:null,settings:null}:method==='notification_subscribe'?{revision:'0',notices:[]}:method==='machines_subscribe'?{subscribed:true}:method==='machines_unsubscribe'?{unsubscribed:true}:method==='pane_unsubscribe'?{unsubscribed:true}:{pong:true};this.frame({id:request,result});if(method==='machines_subscribe')this.frame({event:'machines_changed',kind:'catalog',catalog:catalog()});});}
 close(){this.readyState=3;}
}
Object.assign(globalThis,{WebSocket:FakeSocket,fetch:async(input:RequestInfo|URL)=>{const path=String(input);if(path.includes('/files/git-'))gitCalls++;if(path.endsWith('/machines/open'))return Response.json(grant());return Response.json({authenticated:true});},gitAppFixture:{calls:()=>gitCalls,releaseMonitor(){sockets[1]?.frame({event:'welcome',connection_id:id(20)});},change(enabled:boolean,n:number){git=enabled;connection=id(n);for(const socket of sockets)if(socket.readyState===1)socket.frame({event:'machines_changed',kind:'catalog',catalog:catalog()});}}});
createApp(App).mount('#app');
