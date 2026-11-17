import type {FileScope,FileRead,FileWriteStatus} from '../src/files';
import {W} from './fixtures';
export const FS='a0a0a0a0-a0a0-40a0-80a0-a0a0a0a0a0a0',FD='b0b0b0b0-b0b0-40b0-80b0-b0b0b0b0b0b0';
export const EMPTY_SHA='e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855';
export const fileScopeFixture=():FileScope=>({scope_id:FS,workspace_id:W,project_dir:'/private/project',expires_at:4_000_000_000_000});
export const fileReadFixture=():FileRead=>({document_id:FD,path:'notes.txt',text:'',version:EMPTY_SHA,writable:true,expires_at:4_000_000_000_000});
export const fileStatusFixture=(state:'idle'|'queued'|'saved'='idle'):FileWriteStatus=>({document_id:FD,path:'notes.txt',state,effect:state==='saved'?'replaced':'none',cleanup_incomplete:false,error:null,version:state==='saved'?EMPTY_SHA:null});
