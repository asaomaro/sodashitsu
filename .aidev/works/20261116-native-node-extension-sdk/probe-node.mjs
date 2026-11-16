// Research only: built-in capabilities and public stdio release; not SDK code.
import assert from 'node:assert/strict';
import { setImmediate } from 'node:timers/promises';
if (process.argv[2]==='blocked') {
  let complete=false;
  const accepted=process.stdout.write(Buffer.alloc(2*1024*1024,120),()=>{complete=true;console.error('write callback completed');});
  setTimeout(()=>console.error(JSON.stringify({accepted,timer_before_write:!complete,queued:process.stdout.writableLength})),20);
} else if (['release','unref'].includes(process.argv[2])) {
  const onData = async () => {
    process.stdin.pause();
    process.stdin.removeListener('data', onData);
    await new Promise((resolve, reject) => process.stdout.write('flushed\n', error => error ? reject(error) : resolve()));
    await setImmediate(); // Node stdin pause schedules readStop on nextTick.
    if (process.argv[2]==='unref') {assert.equal(typeof process.stdin.unref,'function');process.stdin.unref();}
    console.error('released without destroy or process.exit');
  };
  process.stdin.on('data', onData);
  console.error('ready');
} else {
  const source='[18446744073709551615,-9223372036854775808,-0.0,0.1,1e-320]';
  const result=JSON.parse(source, (_key,value,context)=> typeof value==='number' && !Number.isSafeInteger(value) && /^-?\d+$/.test(context.source) ? BigInt(context.source) : value);
  assert.equal(result[0],18446744073709551615n);
  assert.equal(result[1],-9223372036854775808n);
  assert(Object.is(result[2],-0));
  const encoded=JSON.stringify(result, (_key,value)=>typeof value==='bigint' ? JSON.rawJSON(value.toString()) : Object.is(value,-0) ? JSON.rawJSON('-0.0') : value);
  assert.equal(encoded,'[18446744073709551615,-9223372036854775808,-0.0,0.1,1e-320]');
  assert.throws(()=>new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(Uint8Array.of(255)));
  assert.equal(new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(Uint8Array.of(239,187,191,123,125)),'\ufeff{}');
  assert.equal('\ud800'.isWellFormed(),false);
  assert.equal(JSON.parse('{"a":0,"\\u0061":1}').a,1);
  console.log(JSON.stringify({node:process.version,source_numbers:encoded,utf8_fatal:true,bom_preserved:true,unpaired_detectable:true,duplicate_overwritten:true}));
}
