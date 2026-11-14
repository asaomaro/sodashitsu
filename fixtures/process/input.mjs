process.stdout.write(JSON.stringify({ready:'input',leaderPid:process.pid})+'\n');
process.stderr.write('fixture diagnostic\n');
if(process.argv[2]==='flood') {
  const chunk=Buffer.alloc(1024*1024,120);
  while(true) {if(!process.stdout.write(chunk))await new Promise(resolve=>process.stdout.once('drain',resolve));}
}
await new Promise(resolve=>process.stdin.once('data',chunk=>{if(chunk.toString()!=='go\n')throw Error('expected go');resolve();}));
process.stderr.write(Buffer.from([0xe6,0x93]));
process.stderr.write(Buffer.from([0x8d,10,255,10]));
process.stderr.write('\x1bsafe\u202e\ntail');
for(let i=0;i<6;i++) process.stdout.write(JSON.stringify({method:'m',id:i})+'\n');
process.stdin.resume();
