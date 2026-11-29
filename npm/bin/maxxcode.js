#!/usr/bin/env node
import { existsSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawn } from 'node:child_process';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const vendorDir = path.join(__dirname, '..', 'vendor', 'Maxx');
const bin = path.join(vendorDir, process.platform === 'win32' ? 'runemaxx.exe' : 'runemaxx');

if (!existsSync(bin)) {
  console.error('[maxxcode] Maxx binary not found. Try reinstalling: npm install maxxcode');
  console.error(`[maxxcode] Expected: ${bin}`);
  process.exit(1);
}

const child = spawn(bin, process.argv.slice(2), {
  detached: true,
  stdio: 'ignore',
  cwd: vendorDir,
});
child.unref();
