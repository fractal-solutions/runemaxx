#!/usr/bin/env node
import { existsSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawn } from 'node:child_process';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const vendorDir = path.join(__dirname, '..', 'vendor', 'Maxx');
const bin = path.join(vendorDir, process.platform === 'win32' ? 'runemaxx.exe' : 'runemaxx');

if (!existsSync(bin)) {
  const installScript = path.join(__dirname, '..', 'lib', 'install.js');
  console.error('[maxxcode] Maxx binary not found.');
  console.error(`[maxxcode] Expected: ${bin}`);
  console.error('[maxxcode] The release binary may not have been downloaded (postinstall may have been blocked).');
  console.error('[maxxcode] Fix:');
  console.error('  - npm:  npm install -g maxxcode --allow-scripts=maxxcode');
  console.error('  - bun:  bun add -g maxxcode && bun pm -g trust maxxcode');
  console.error(`  - manual: node "${installScript}"`);
  process.exit(1);
}

const child = spawn(bin, process.argv.slice(2), {
  detached: true,
  stdio: 'ignore',
  cwd: vendorDir,
});
child.unref();
