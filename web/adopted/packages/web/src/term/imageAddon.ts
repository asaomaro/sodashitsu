import type { ITerminalAddon } from "../../../../../src/direct-terminal.js";

/** Inline images are painted directly by `TerminalImages` from native Snapshots. */
export function createImageAddon(): ITerminalAddon | null {
  return null;
}
