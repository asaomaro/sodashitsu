import { describe, expect, it } from 'vitest';
import { findPathCandidates } from '../../adopted/packages/web/src/term/fileLinks';

describe('numeric file paths', () => {
  it('accepts numeric names with path separators without treating a version as a path', () => {
    const paths = findPathCandidates('/123 ./123 dir/123 1.2.3').map(candidate => candidate.paths[0]);
    expect(paths).toEqual(['/123', './123', 'dir/123']);
  });
  it('preserves positions and ordinary names', () => {
    expect(findPathCandidates('./123:12:3 src/main.ts').map(c => [c.paths[0], c.end])).toEqual([
      ['./123', 10], ['src/main.ts', 22],
    ]);
  });
});
