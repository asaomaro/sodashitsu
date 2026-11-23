// Resolve the actual viewport after successive physical reads, including delta-only paints.
import Headless from '@xterm/headless';
import { createInterface } from 'node:readline';

const [columns, rows] = process.argv.slice(2).map(Number);
const terminal = new Headless.Terminal({ cols: columns, rows, allowProposedApi: true });
const input = createInterface({ input: process.stdin });
console.log('ready');
try {
  for await (const line of input) {
    const { data, labels } = JSON.parse(line);
    if (data) await new Promise(resolve => terminal.write(Buffer.from(data, 'base64'), resolve));
    const buffer = terminal.buffer.active;
    const text = Array.from({ length: rows }, (_, y) => buffer.getLine(buffer.baseY + y)?.translateToString(true) ?? '');
    const matches = labels.map(label =>
      text.reduce((count, row) => count + row.split(label).length - 1, 0));
    console.log(JSON.stringify({ active: buffer.type, matches }));
  }
} finally {
  terminal.dispose();
}
