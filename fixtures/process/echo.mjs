import {createInterface} from 'node:readline';
process.stdout.write(JSON.stringify({ready:'node'})+'\n');
process.stderr.write('node diagnostic\n');
const input=createInterface({input:process.stdin,crlfDelay:Infinity});
input.on('line',line=>process.stdout.write(line+'\n'));
