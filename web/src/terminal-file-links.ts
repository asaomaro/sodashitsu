import { cells, type Row, type Snapshot } from './protocol';

export interface NativeFileLink {
  candidate: { kind: 'path'|'file_uri'; value: string };
  label: string;
  /** Zero-based native buffer cells; the end is exclusive. */
  range: { start: {x:number;y:number}; end: {x:number;y:number} };
  position?: { line:number; column?:number };
}
export interface NativeFileCandidates { rowKeys: readonly string[]; candidates: NativeFileLink[] }
const MAX_ROWS=8, MAX_CELLS=8192, MAX_CANDIDATES=8, MAX_BYTES=12*1024;
const encoder=new TextEncoder();
const URL_RE=/[A-Za-z][A-Za-z0-9+.-]*:\/\/\S+/g;
const SEGMENT='[^\\s"\'`<>|()\\[\\]{}:;,*?=\\\\/]+';
const TOKEN_RE=new RegExp(`(?:[A-Za-z]:[\\\\/]|~[\\\\/]|\\.{1,2}[\\\\/]|[\\\\/])?${SEGMENT}(?:[\\\\/]${SEGMENT})*[\\\\/]?`,'g');
const POSITION_RE=/^(?::(\d+)(?::(\d+))?|\((\d+)(?:,\s*(\d+))?\))/;
const EXTENSION_RE=/\.[A-Za-z0-9_+-]{1,10}$/;
type Point={x:number;y:number;width:number;uri:string|null};
type Segment={start:number;end:number;point:Point};
function fileUri(uri:string):boolean {
  if(uri.length>16*1024||!/^file:\//i.test(uri)||/[\\?#\u0000-\u001f\u007f-\u009f]/u.test(uri)||/%(?![\da-f]{2})/iu.test(uri))return false;
  try {
    const authority=uri.slice(uri.indexOf(':')+1);
    if(authority.startsWith('//')&&/[@:]/u.test(authority.slice(2).split('/')[0]!))return false;
    const url=new URL(uri);
    if(url.protocol!=='file:'||url.username||url.password||url.port||url.search||url.hash)return false;
    const path=decodeURIComponent(url.pathname);
    return path.startsWith('/')&&!/^[/\\]{2}/u.test(path)&&!/[\u0000-\u001f\u007f-\u009f]/u.test(path);
  } catch{return false;}
}
function range(segments:Segment[],start:number,end:number):NativeFileLink['range']|null {
  function at(index:number):Point|undefined {
    let low=0,high=segments.length;
    while(low<high){const mid=(low+high)>>>1;if(segments[mid]!.end<=index)low=mid+1;else high=mid;}
    const segment=segments[low];return segment&&segment.start<=index?segment.point:undefined;
  }
  const first=at(start),last=at(end-1);
  return first&&last?{start:{x:first.x,y:first.y},end:{x:last.x+last.width,y:last.y}}:null;
}
function position(text:string):{length:number;value:{line:number;column?:number}}|null {
  const m=POSITION_RE.exec(text);if(!m)return null;
  const line=Number(m[1]??m[3]),raw=m[2]??m[4],column=raw===undefined?undefined:Number(raw);
  if(!Number.isSafeInteger(line)||line<=0||(column!==undefined&&(!Number.isSafeInteger(column)||column<=0)))return null;
  return {length:m[0].length,value:column===undefined?{line}:{line,column}};
}
/** Extract candidates only from the supplied painted native snapshot. */
export function fileCandidates(snapshot:Snapshot,bufferRow:number):NativeFileCandidates {
  const order=snapshot.header.alternate_active?snapshot.header.alternate:snapshot.header.normal;
  if(!Number.isInteger(bufferRow)||bufferRow<0||bufferRow>=order.lines.length)return {rowKeys:[],candidates:[]};
  const row=(y:number):Row|undefined=>snapshot.rows.get(order.lines[y]!);
  let first=bufferRow,last=bufferRow;
  while(first>0&&row(first-1)?.wrapped&&bufferRow-first<MAX_ROWS)first--;
  while(last+1<order.lines.length&&row(last)?.wrapped&&last-bufferRow<MAX_ROWS)last++;
  const rowKeys=order.lines.slice(first,last+1);
  if((first>0&&row(first-1)?.wrapped)||row(last)?.wrapped||rowKeys.length*snapshot.header.cols>MAX_CELLS)return {rowKeys,candidates:[]};
  let text='';const segments:Segment[]=[];
  for(let y=first;y<=last;y++) {
    const line=row(y);if(!line)return {rowKeys,candidates:[]};
    let span=0;
    for(const cell of cells(line)) {
      while(span+1<line.styles.length&&line.styles[span+1]!.column<=cell.column)span++;
      if(!cell.width)continue;
      const chars=cell.text==='\t'?' ':cell.text;
      const point={x:cell.column,y,width:cell.width,uri:line.styles[span]?.hyperlink??null};
      const start=text.length;text+=chars;segments.push({start,end:text.length,point});
    }
  }
  const found:{start:number;end:number;link:NativeFileLink}[]=[];
  for(let i=0;i<segments.length;) {
    const firstSegment=segments[i]!,uri=firstSegment.point.uri;if(uri===null){i++;continue;}
    let j=i+1;while(j<segments.length&&segments[j]!.point.uri===uri)j++;
    const start=firstSegment.start,end=segments[j-1]!.end,cellRange=range(segments,start,end);
    if(cellRange&&encoder.encode(uri).length<=MAX_BYTES&&fileUri(uri))found.push({start,end,link:{candidate:{kind:'file_uri',value:uri},label:text.slice(start,end),range:cellRange}});
    i=j;
  }
  const explicitPrefix=[0];for(const segment of segments)explicitPrefix.push(explicitPrefix[explicitPrefix.length-1]!+(segment.point.uri===null?0:1));
  function overlapsExplicit(start:number,end:number):boolean {
    let low=0,high=segments.length;
    while(low<high){const mid=(low+high)>>>1;if(segments[mid]!.end<=start)low=mid+1;else high=mid;}
    const first=low;high=segments.length;
    while(low<high){const mid=(low+high)>>>1;if(segments[mid]!.start<end)low=mid+1;else high=mid;}
    return explicitPrefix[low]!==explicitPrefix[first];
  }
  const urls=text.matchAll(URL_RE);let nextUrl=urls.next();let plainCount=0;
  for(const m of text.matchAll(TOKEN_RE)) {
    if(plainCount>=MAX_CANDIDATES)break;
    const start=m.index;let token=m[0];
    while(!nextUrl.done&&nextUrl.value.index+nextUrl.value[0].length<=start)nextUrl=urls.next();
    if(!nextUrl.done&&start<nextUrl.value.index+nextUrl.value[0].length&&start+token.length>nextUrl.value.index)continue;
    const stripped=token.replace(/\.+$/u,'');const trimmed=stripped!==token&&stripped!==''&&!/[\\/]$/u.test(stripped);
    if(trimmed)token=stripped;
    if((!/[\\/]/u.test(token)&&(!/[A-Za-z\u0080-\uffff]/u.test(token)||!EXTENSION_RE.test(token)))||encoder.encode(token).length>4096)continue;
    let end=start+token.length;const p=trimmed?null:position(text.slice(end));if(p)end+=p.length;
    if(overlapsExplicit(start,end))continue;
    const cellRange=range(segments,start,end);if(!cellRange)continue;
    const link:NativeFileLink={candidate:{kind:'path',value:token},label:text.slice(start,end),range:cellRange};
    if(p)link.position=p.value;
    found.push({start,end,link});plainCount++;
  }
  found.sort((a,b)=>a.start-b.start||a.end-b.end);
  const candidates:NativeFileLink[]=[];let total=0;
  for(const item of found) {
    const bytes=encoder.encode(item.link.candidate.value).length;
    if(candidates.length>=MAX_CANDIDATES)break;
    if(total+bytes>MAX_BYTES)continue;
    total+=bytes;candidates.push(item.link);
  }
  return {rowKeys,candidates};
}
