// Interpret the outer PTY transcript like an actual terminal emulator.
import Headless from '@xterm/headless';
import { readFileSync } from 'node:fs';

const [columns, rows] = process.argv.slice(2).map(Number);
const terminal = new Headless.Terminal({ cols: columns, rows, allowProposedApi: true });
await new Promise(resolve => terminal.write(new Uint8Array(readFileSync(0)), resolve));
const buffer = terminal.buffer.active;
const lines = [], colors = [], inverse = [];
for (let y = 0; y < rows; y++) {
  const line = buffer.getLine(buffer.baseY + y);
  lines.push(line?.translateToString(true) ?? '');
  colors.push(Array.from({ length: columns }, (_, x) => {
    const cell = line?.getCell(x);
    return cell?.isFgRGB() ? cell.getFgColor() : null;
  }));
  inverse.push(Array.from({ length: columns }, (_, x) => Boolean(line?.getCell(x)?.isInverse())));
}
process.stdout.write(JSON.stringify({
  active: buffer.type,
  history: buffer.baseY,
  cursor: [buffer.cursorX, buffer.cursorY],
  cursorHidden: terminal._core.coreService.isCursorHidden,
  lines,
  colors,
  inverse,
}));
terminal.dispose();
