import type { Begin, Commit, Document, Row, Style } from '../src/protocol';
export const P = '11111111-1111-4111-8111-111111111111', R = '22222222-2222-4222-8222-222222222222';
export const W = '33333333-3333-4333-8333-333333333333', T = '44444444-4444-4444-8444-444444444444', C = '55555555-5555-4555-8555-555555555555';
export const style: Style = { foreground:'foreground',background:'background',underline_color:null,underline:'none',bold:false,dim:false,italic:false,blink:false,overline:false,inverse:false,hidden:false,strikethrough:false };
export const nativeRow = (key:string,text=' a'): Row => ({key,text,cells:[5,5],styles:[{column:0,style:{...style},hyperlink:null}],wrapped:false,wide_wrap_pad:false});
export const header = (sequence='1',base_sequence:string|null=null): Begin => ({
  event:'terminal_begin',pane_id:P,run_id:R,sequence,base_sequence,cols:2,rows:1,
  normal:{history:0,cursor:[1,0],lines:['normal']},alternate:{history:0,cursor:[0,0],lines:['alternate']},alternate_active:false,
  cursor:{visible:true,shape:'block',blinking:false},
  input:{application_cursor:false,application_keypad:false,bracketed_paste:false,focus_reporting:false,mouse_click:false,mouse_motion:false,mouse_drag:false,mouse_sgr:false,mouse_utf8:false,alternate_scroll:false,line_feed_new_line:false,disambiguate_escape_codes:false,report_event_types:false,report_alternate_keys:false,report_all_keys_as_escape:false,report_associated_text:false},
  host_palette:{foreground:[248,248,242],background:[40,42,54],cursor:[248,248,242],ansi:Array.from({length:256},()=>[0,0,0] as const)},
  limits:{min_columns:2,max_columns:4096,max_rows:4096,visible_cells:1_000_000,allocated_cells:2_000_000,scrollback:5000},
  palette:[],metadata:{title:'',cwd_uri:null,progress:null},
});
export const commit = (sequence='1'): Commit => ({event:'terminal_commit',pane_id:P,run_id:R,sequence,exit:null,error:null});
export const rows = (items:readonly unknown[]=[nativeRow('normal'),nativeRow('alternate')],sequence='1') => ({event:'terminal_rows',pane_id:P,run_id:R,sequence,rows:items});
export const emptyDocument = ():Document => ({schema_version:1,snapshot:{saved_ms:0,groups:[],workspaces:[],focus:null}});
export const domain = ():Document => ({schema_version:1,snapshot:{saved_ms:0,groups:[],workspaces:[{id:W,label:'',cwd:'/tmp',project_dir:null,group_id:null,active_tab_id:T,tabs:[{id:T,label:'',focused_pane_id:P,zoomed_pane_id:null,layout:{kind:'pane',pane_id:P},views:[],panes:[{id:P,label:null,content:{kind:'terminal',cwd:'/tmp',shell:'/bin/sh'}}]}]}],focus:{workspace_id:W,tab_id:T,pane_id:P}}});
