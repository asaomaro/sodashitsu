import { P, R } from './fixtures';
export const extensionEntry=()=>({id:'sample',execution:{kind:'native',program:'/tmp/peer',args:['--value','日本語']},description:'sample',enabled:true,allow:['script-html'],main_view:null,views:[],on_unresponsive:'pass',cwd:null});
export const extensionCandidate=()=>({key:'user:sample',digest:'a'.repeat(64),scope:'user',root:null,entry:extensionEntry(),decision:'eligible',disabled_by_user:false,group_writable:false});
export const extensionRow=()=>({key:'user:sample',id:'sample',scope:'user',configured_enabled:true,disabled_by_user:false,group_writable:false,decision:'eligible',state:'running',failures:0,run_id:R,digest:'a'.repeat(64),last_exit:null});
export const extensionRecord=()=>({operation_id:P,write_id:R,key:'user:sample',digest:'a'.repeat(64),change:{kind:'enabled',enabled:false},status:'succeeded',changed:true,error:null,effect:'replaced',cleanup_incomplete:false});
