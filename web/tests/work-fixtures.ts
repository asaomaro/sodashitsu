import {createHash} from 'node:crypto';
import type {WorkCatalogue, WorkKind, WorkRead} from '../src/work-inspection';
import {W} from './fixtures';
export const WC='aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa', WI='bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb', WR='cccccccc-cccc-4ccc-8ccc-cccccccccccc';
export const OTHER='dddddddd-dddd-4ddd-8ddd-dddddddddddd';
export const workText='---\nname: example\ndescription: private fixture\n---\n日本語\r\n';
export const hash=(s:string)=>createHash('sha256').update(s).digest('hex');
export function workCatalogueFixture(kind:WorkKind='codex'):WorkCatalogue {
 return {catalogue_id:WC,workspace_id:W,kind,expires_at:4_000_000_000_000,partial:false,diagnostics:[],duplicates:0,
  skills:[{id:WI,source:{role:'project',ancestor:0},path:'example/SKILL.md',version:hash(workText),name:'example',description:'private fixture',name_default:false,description_default:false,nonstandard_name:false}],
  rules:[{id:WR,source:{role:'project',ancestor:1},path:'AGENTS.md',version:hash('private rule')}]};
}
export function workReadFixture(text=workText,path:string|null=null,item=WI):WorkRead {return {catalogue_id:WC,item_id:item,path,version:hash(text),text};}
