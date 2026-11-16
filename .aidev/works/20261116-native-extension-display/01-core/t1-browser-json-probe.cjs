// Research evidence only: private about:blank, no product state or credentials.
const {chromium}=require('/workspaces/sodashiitsu-rust/web/node_modules/@playwright/test');
(async()=>{
  const browser=await chromium.launch({headless:true});
  try{
    const page=await browser.newPage();
    const result=await page.evaluate(()=>{
      const raw='{"max":18446744073709551615,"min":-9223372036854775808,"float":1e20,"zero":-0.0}';
      const value=JSON.parse(raw,(_key,value,context)=>typeof value==='number'&&context&&/^-?\d+$/.test(context.source)&&!Number.isSafeInteger(value)?BigInt(context.source):value);
      return {max:String(value.max),maxType:typeof value.max,min:String(value.min),minType:typeof value.min,floatType:typeof value.float,negativeZero:Object.is(value.zero,-0)};
    });
    console.log(JSON.stringify({browser:browser.version(),result}));
    if(result.max!=='18446744073709551615'||result.min!=='-9223372036854775808'||result.maxType!=='bigint'||result.minType!=='bigint'||result.floatType!=='number'||!result.negativeZero)throw Error('reviver source unavailable');
  }finally{await browser.close();}
})().catch(error=>{console.error(error);process.exitCode=1;});
