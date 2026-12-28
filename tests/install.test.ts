import { expect, test } from 'bun:test';
import { mkdirSync, mkdtempSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const file = 'scripts/install.sh';
const script = readFileSync(file, 'utf8');

// A Mac has a very old bash, and that is the one the script runs with.
test.if(process.platform === 'darwin')('the Mac’s own bash can run the installer to its end', () => {
  expect(script.startsWith('#!/bin/bash\n')).toBe(true);
  // The old bash only finds out about a mistake inside $( ) when it gets there, so every one of them stays simple.
  expect(script).not.toMatch(/\$\([^()]*\bcase\b/);
  expect(Bun.spawnSync(['/bin/bash', '-n', file]).exitCode).toBe(0);

  const dir = mkdtempSync(join(tmpdir(), 'tota-copies-'));
  const paths = ['Tota.app', '.Tota-old-1.app', 'else where/Tota.app'].map((p) => join(dir, p));
  paths.forEach((p) => mkdirSync(p, { recursive: true }));
  const fn = script.match(/^other_copies\(\) \{\n[\s\S]*?^\}/m)![0];
  const end = script.match(/^others=[\s\S]*?^\[ -z "\$others" \].*$/m)![0];
  const run = (found: string[]) =>
    Bun.spawnSync(['/bin/bash', '-c', `set -euo pipefail\napp=$1 old=$2; shift 2; all=("$@")\nmdfind() { printf '%s\\n' "\${all[@]}"; }\n${fn}\n${end}\necho end`, '-', paths[0], paths[1], ...found]).stdout.toString();
  expect(run([...paths, join(dir, 'gone.app')])).toEndWith(`:\n${paths[2]}\nend\n`);
  expect(run(paths.slice(0, 2))).toBe('end\n');
});
