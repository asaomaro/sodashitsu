import { extensionEntry } from './extension-fixtures';
import { P, R } from './fixtures';
export const registrationSourceFixture=()=>({target:{scope:'user'},root:null,path:'/tmp/state/extensions.json',status:'ready',exists:true,version:'a'.repeat(64),document:{schema_version:1,extensions:[extensionEntry()]},problem:null});
export const registrationRecordFixture=()=>({operation_id:P,write_id:R,key:'registration:user:sample',digest:'a'.repeat(64),change:{kind:'registration_replace',target:{scope:'user'},id:'sample',may_stop_run:true},status:'succeeded',changed:true,error:null,effect:'replaced',cleanup_incomplete:false});
