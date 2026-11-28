import type { Locality } from './terminal-file-api';
export const terminalFileLocalityChanged = 'soda-terminal-file-locality-changed';
const key = 'sodashitsu.terminal-file-locality';
let memory: Locality = 'auto';
let volatile = false;
export function readTerminalFileLocality(): Locality {
  if (!volatile) try {
    const value = localStorage.getItem(key);
    memory = value === 'auto' || value === 'local' || value === 'remote' ? value : 'auto';
  } catch { /* storage may be disabled */ }
  return memory;
}
export function writeTerminalFileLocality(value: Locality): void {
  memory = value;
  try { localStorage.setItem(key,value); volatile = false; } catch { volatile = true; }
  if (typeof window !== 'undefined') window.dispatchEvent(new Event(terminalFileLocalityChanged));
}
if (typeof window !== 'undefined') window.addEventListener('storage', event => {
  if (event.key === key || event.key === null) { volatile = false; readTerminalFileLocality(); window.dispatchEvent(new Event(terminalFileLocalityChanged)); }
});
