import { expect, it } from 'vitest';
import { fileCandidates } from '../src/terminal-file-links';
import type { Row, Snapshot } from '../src/protocol';
import { header, style } from './fixtures';

type Part={text:string;width?:number;uri?:string|null};
const encoder=new TextEncoder();
function row(key:string,parts:Part[],wrapped=false):Row {
  let text='',column=0,last:string|null|undefined=undefined;const packed:number[]=[],styles:Row['styles'][number][]=[];
  for(const part of parts){const width=part.width??1,uri=part.uri??null;if(uri!==last){styles.push({column,style,hyperlink:uri});last=uri;}text+=part.text;packed.push((encoder.encode(part.text).length<<2)|width);column++;if(width===2){packed.push(0);column++;}}
  return {key,text,cells:packed,styles,wrapped,wide_wrap_pad:false};
}
const chars=(text:string,uri:string|null=null):Part[]=>[...text].map(text=>({text,uri}));
function snapshot(rows:Row[],alternate=false):Snapshot {
  const h=header();h.cols=Math.max(...rows.map(r=>r.cells.length));h.rows=rows.length;h.normal={history:0,cursor:[0,0],lines:rows.map(r=>r.key)};h.alternate={history:0,cursor:[0,0],lines:rows.map(r=>r.key)};h.alternate_active=alternate;
  return {header:h,rows:new Map(rows.map(r=>[r.key,r])),exit:null,error:null,reset:false};
}
it('finds paths, suffix positions and excludes URLs without expanding diff prefixes',()=>{
  const s=snapshot([row('a',chars('https://site.test/src/a.ts src/main.rs:12:3 b/lib.rs(4, 2) README.md ./README'))]);
  const found=fileCandidates(s,0).candidates;
  expect(found.map(v=>v.candidate.value)).toEqual(['src/main.rs','b/lib.rs','README.md','./README']);
  expect(found[0]!.position).toEqual({line:12,column:3});expect(found[1]!.position).toEqual({line:4,column:2});
  expect(found[0]!.label).toBe('src/main.rs:12:3');
});
it('accepts numeric paths with separators but rejects bare numeric versions and words',()=>{
  const s=snapshot([row('a',chars('./123 /123 123/456 123\\456 version1.2.3 1.2.3 README README.md'))]);
  expect(fileCandidates(s,0).candidates.map(v=>v.candidate.value)).toEqual(['./123','/123','123/456','123\\456','version1.2.3','README.md']);
});
it('maps native wide, combining and wrapped cells to exclusive buffer coordinates',()=>{
  const a=row('a',[{text:'界',width:2},{text:' '},...chars('src/')],true);
  const b=row('b',[{text:'é'},...chars('x.ts:9')]);
  const result=fileCandidates(snapshot([a,b]),1);
  expect(result.rowKeys).toEqual(['a','b']);
  expect(result.candidates).toHaveLength(1);
  expect(result.candidates[0]).toMatchObject({candidate:{kind:'path',value:'src/éx.ts'},range:{start:{x:3,y:0},end:{x:7,y:1}},position:{line:9}});
});
it('uses explicit file URI ranges and never reinterprets other OSC 8 text',()=>{
  const parts=[...chars('local.txt','file://foreign/secret'),...chars(' '),...chars('shown','file:///tmp/a%20b'),...chars(' '),...chars('unsafe.rs','javascript:bad'),...chars(' '),...chars('invalid.rs','file:///bad%zz'),...chars(' '),...chars('relative.rs','file:relative'),...chars(' '),...chars('query.rs','file:///tmp/a?')];
  const result=fileCandidates(snapshot([row('a',parts)]),0).candidates;
  expect(result.map(v=>v.candidate)).toEqual([{kind:'file_uri',value:'file://foreign/secret'},{kind:'file_uri',value:'file:///tmp/a%20b'}]);
  expect(result[1]!.label).toBe('shown');
});
it('limits candidates and UTF-8 candidate budget',()=>{
  const names=Array.from({length:12},(_,i)=>`f${i}.txt`).join(' ');
  expect(fileCandidates(snapshot([row('a',chars(names))]),0).candidates).toHaveLength(8);
  const huge=Array.from({length:4},(_,i)=>[...chars('x',`file:///tmp/${'a'.repeat(3990)}${i}`),...chars(' ')]).flat();
  expect(fileCandidates(snapshot([row('a',huge)]),0).candidates).toHaveLength(3);
});
it('rejects cut logical rows and oversized cell spans',()=>{
  const rows=Array.from({length:19},(_,i)=>row(String(i),chars('x'),i<18));
  expect(fileCandidates(snapshot(rows),9).candidates).toEqual([]);
  const large=Array.from({length:3},(_,i)=>row(String(i),chars('x'.repeat(3000)),i<2));
  expect(fileCandidates(snapshot(large),1).candidates).toEqual([]);
});
it('does not read missing rows or invent output for invalid buffer positions',()=>{
  const s=snapshot([row('a',chars('one.ts'))]);
  expect(fileCandidates(s,-1)).toEqual({rowKeys:[],candidates:[]});
  (s.rows as Map<string,Row>).delete('a');expect(fileCandidates(s,0).candidates).toEqual([]);
});
it('merges an OSC 8 URI across wrapped rows and respects alternate buffer order',()=>{
  const uri='file:///tmp/space%20name.txt';
  const a=row('alt-a',chars('hello',uri),true),b=row('alt-b',chars('world',uri));
  const normal=row('normal',chars('wrong.txt'));
  const s=snapshot([a,b],true);s.header.normal={history:0,cursor:[0,0],lines:['normal']};(s.rows as Map<string,Row>).set('normal',normal);
  const result=fileCandidates(s,1);expect(result.rowKeys).toEqual(['alt-a','alt-b']);
  expect(result.candidates).toEqual([{candidate:{kind:'file_uri',value:uri},label:'helloworld',range:{start:{x:0,y:0},end:{x:5,y:1}}}]);
});
it('skips an oversize candidate without hiding a later valid path',()=>{
  const uri=`file:///tmp/${'a'.repeat(12*1024)}`;
  const result=fileCandidates(snapshot([row('a',[...chars('x',uri),...chars(' valid.ts')])]),0);
  expect(result.candidates.map(c=>c.candidate.value)).toEqual(['valid.ts']);
});
it('maps long cell text without expanding a point per UTF-16 unit',()=>{
  const long='e'+'\u0301'.repeat(4000);
  const result=fileCandidates(snapshot([row('a',[{text:long},...chars(' a.ts')])]),0);
  expect(result.candidates).toHaveLength(1);
  expect(result.candidates[0]!.range).toEqual({start:{x:2,y:0},end:{x:6,y:0}});
});
