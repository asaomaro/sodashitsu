// Actual Vue/owners, bounded fake transport. Not provider or authorization acceptance.
import {createApp,h,shallowRef} from 'vue';
import WorkspaceFiles from '../../src/components/WorkspaceFiles.vue';
import {FileClient} from '../../src/file-client';
import {FileOperations} from '../../src/file-operations';
import {fileHash,type FileWriteStatus} from '../../src/files';
import {OperationError,type Phase} from '../../src/client';
import {domain,W} from '../fixtures';
import {fileScopeFixture,fileReadFixture} from '../file-fixtures';
import '../../src/style.css';
const workspace=shallowRef({...domain().snapshot.workspaces[0]!,project_dir:'/private/project'}),open=shallowRef(false),revision=shallowRef(0);
const boundary={keys:0,paste:0,wheel:0};for(const [event,key] of [['keydown','keys'],['paste','paste'],['wheel','wheel']] as const)document.body.addEventListener(event,()=>boundary[key]++);
const saves:{id:string;text:string}[]=[],statuses:string[]=[],reads:string[]=[],lists:string[]=[];
let currentText=Array.from({length:40},(_,i)=>'line-'+(i+1)).join('\n'),hold=false,release:(()=>void)|null=null,unknown=false,external=false,lastId='',lastText='';
function receipt(state:'queued'|'saved'='queued'):Promise<FileWriteStatus>{return fileHash(lastText).then(version=>({document_id:lastId,path:'notes.txt',state,effect:state==='saved'?'replaced':'none',cleanup_incomplete:false,error:null,version:state==='saved'?version:null}));}
const transport={phase:'ready' as Phase,filesGeneration:1,
 async fileScope(){return {...fileScopeFixture(),workspace_id:W,project_dir:workspace.value.project_dir};},
 async fileList(_scope:string,path:string){lists.push(path);return {path,entries:path===''?[{name:'folder',kind:'directory' as const},{name:'notes.txt',kind:'file' as const}]:[{name:'other.txt',kind:'file' as const}],limited:false,skipped:0};},
 async fileSearch(_scope:string,_path:string,_query:string,mode:string){return {matches:[{path:'notes.txt',line:mode==='name'?null:30,snippet:mode==='name'?null:'<b>plain text</b>'}],limited:false,skipped:0};},
 async fileRead(_scope:string,path:string){reads.push(path);const text=external?'external update':currentText;if(hold)await new Promise<void>(resolve=>{release=resolve;});return {...fileReadFixture(),document_id:crypto.randomUUID(),path,text,version:await fileHash(text)};},
 async fileSave(id:string,text:string){saves.push({id,text});lastId=id;lastText=text;currentText=text;if(unknown)throw new OperationError('outcome_unknown');return receipt();},
 async fileStatus(id:string){statuses.push(id);return receipt('saved');},
};
const owner=new FileOperations(transport,()=>revision.value++),explorer=new FileClient(transport,()=>{owner.sync(explorer.available?explorer.scope:null,explorer.generation);revision.value++;});
function view(){explorer.view(workspace.value,open.value);owner.sync(explorer.available?explorer.scope:null,explorer.generation);revision.value++;}
createApp({setup:()=>()=>h(WorkspaceFiles,{open:open.value,phase:transport.phase,revision:revision.value,explorer,owner,workspace:workspace.value,onClose:()=>{open.value=false;view();}})}).mount('#fixture');
const opener=document.createElement('button');opener.id='files-opener';opener.dataset.filesOpener='';opener.textContent='ファイル';opener.onclick=()=>{open.value=true;view();};document.body.prepend(opener);
const fallback=document.createElement('button');fallback.dataset.filesOpener='';fallback.id='fallback-files-opener';fallback.textContent='ファイルへ戻る';document.body.append(fallback);
Object.assign(globalThis,{filesUI:{boundary,saves,statuses,reads,lists,crlf(){currentText=currentText.replaceAll('\n','\r\n');},hold(){hold=true;},release(){hold=false;release?.();release=null;},unknown(){unknown=true;},external(){external=true;},project(project:string|null){workspace.value={...workspace.value,project_dir:project as string};explorer.observe([workspace.value]);view();},epoch(){transport.filesGeneration++;view();},removeOpener(){opener.remove();},draft:()=>owner.document?.draft,dirty:()=>owner.document?.dirty,dispose:async()=>{await Promise.all([explorer.dispose(),owner.dispose()]);}}});
