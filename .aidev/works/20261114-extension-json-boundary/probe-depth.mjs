const cases=[];
for(const depth of [128,1024,4096,32768,131072]) for(const kind of ['array','object']) {
  const text=(kind==='array'?'[':'{"x":').repeat(depth)+'0'+(kind==='array'?']':'}').repeat(depth);
  const start=performance.now();
  try {const output=JSON.stringify(JSON.parse(text));cases.push({kind,depth,inputBytes:Buffer.byteLength(text),ok:true,outputBytes:Buffer.byteLength(output),elapsedMs:performance.now()-start});}
  catch(error){cases.push({kind,depth,ok:false,error:error.constructor.name,elapsedMs:performance.now()-start});}
}
console.log(JSON.stringify({node:process.version,scope:'Language behavior research, not formal application performance.',cases},null,2));
