process.stdout.write(JSON.stringify({ready:'requests',leaderPid:process.pid})+'\n');
process.stderr.write('fixture diagnostic\n');
const chunks = [Buffer.from([255,10]),Buffer.from('x\n'),Buffer.alloc(4*1024*1024+1,120),Buffer.from('\n'),Buffer.from('{"method":"m","id":"native-request","params":{"x":1}}\n'),Buffer.from('x\n'.repeat(19)),Buffer.from('{"method":"m"}\n'),Buffer.from('x\n'.repeat(20)),Buffer.from('{"method":"after-stop"}\n')];
for (const chunk of chunks) {
  if (!process.stdout.write(chunk)) await new Promise(resolve=>process.stdout.once('drain',resolve));
}
process.stdin.resume();
