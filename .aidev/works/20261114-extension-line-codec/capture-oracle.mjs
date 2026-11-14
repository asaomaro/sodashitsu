import {readFile,writeFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {pathToFileURL} from 'node:url';
const manifest=JSON.parse(await readFile(new URL('./source-manifest.json',import.meta.url),'utf8'));
for(const [p,expected] of Object.entries(manifest.sha256))if(createHash('sha256').update(await readFile(manifest.root+'/'+p)).digest('hex')!==expected)throw Error('Reference changed: '+p);
const {LineReader}=await import(pathToFileURL(manifest.root+'/packages/server/src/extensions/lineReader.ts').href);
const cases=[];
const hex=s=>Buffer.from(s).toString('hex');
const push=(data,repeat=1)=>({op:'push',hex:data,repeat});
const drain={op:'drain'},next={op:'next'};
function add(name,maxBytes,actions){const reader=maxBytes===null?new LineReader():new LineReader(maxBytes);const steps=actions.map(a=>{let items=[];if(a.op==='push')reader.push(Buffer.from(a.hex,'hex').length?Buffer.concat(Array(a.repeat).fill(Buffer.from(a.hex,'hex'))):Buffer.alloc(0));else if(a.op==='next'){const item=reader.next();if(item)items=[item];}else{for(let item;(item=reader.next())!==null;)items.push(item);}return {...a,items,heldBytes:reader.heldBytes()};});cases.push({name,maxBytes,steps});}
add('basic',16,[push(hex('{}\n[]\r\n \t\r\n')),next,next,next]);
add('partial-utf8',16,[push('e693'),drain,push('8de888b50a'),drain]);
add('bom-and-invalid',16,[push('efbbbfe6938d0aff0aefbbbf0a'),drain]);
add('pending-order',4,[push(hex('ok\nx\nabcde')),next,push(hex('ignored\ngood\n')),drain]);
add('discard-across-chunks',4,[push(hex('abcde')),drain,push(hex('more')),drain,push(hex('\n{}\n')),drain]);
add('limit-crlf',4,[push(hex('abcd\r\nabcde\n')),drain]);
add('split-crlf-limit',4,[push(hex('abcd\r')),drain,push(hex('\n{}\n')),drain]);
add('zero-limit',0,[push(hex('\n\r\n \n')),drain,push(hex('x')),drain,push(hex('\n')),drain]);
add('partial-eof',16,[push(hex('{"a":1}')),drain,next]);
add('many-tiny-parts',128,[...Array.from({length:100},()=>push('61')),push('0a'),drain]);
for(const bytes of ['f09f98800a','f09f0a','eda0800a','c0800a','0c0a','000a','efbbbfefbbbf0a'])add('utf8-'+bytes,16,[push(bytes),drain]);
// Compress large input descriptors: do not materialize millions of array slots.
function large(name,count,withNl){const reader=new LineReader();const b=Buffer.alloc(count,0x20);reader.push(withNl?Buffer.concat([b,Buffer.from('\n')]):b);const held=reader.heldBytes();const items=[];for(let item;(item=reader.next())!==null;)items.push(item);cases.push({name,maxBytes:null,steps:[{...push('20',count),...(withNl?{suffix:'0a'}:{}),items:[],heldBytes:held},{op:'drain',items,heldBytes:reader.heldBytes()}]});}
large('default-limit-exact-blank',4*1024*1024,true);large('default-limit-over-line',4*1024*1024+1,true);large('default-limit-over-tail',4*1024*1024+1,false);
let seed=0x5adababe;const random=()=>{seed^=seed<<13;seed^=seed>>>17;seed^=seed<<5;return seed>>>0;};
for(let i=0;i<128;i++){const actions=[];for(let j=0;j<10;j++){const bytes=Buffer.from(Array.from({length:random()%20},()=>{const r=random();return r%4===0?10:r%4===1?13:r&255;}));actions.push(push(bytes.toString('hex')));if(random()%2)actions.push(random()%2?next:drain);}actions.push(drain);add('random-'+i,[0,4,8,16,64][i%5],actions);}
await writeFile('fixtures/extension-lines.json',JSON.stringify({schemaVersion:1,source:manifest,node:process.version,defaultMaxBytes:4*1024*1024,descriptor:'push hex repeated repeat times plus optional hex suffix; items are next/drain output; heldBytes is observed after each action',cases},null,2)+'\n');
console.log(JSON.stringify({cases:cases.length,steps:cases.reduce((n,c)=>n+c.steps.length,0)}));
