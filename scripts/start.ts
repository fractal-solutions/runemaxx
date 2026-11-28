/** One-command launcher: ensure .env exists, put cargo on PATH, then run the app. */
import { existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const examplePath = fileURLToPath(new URL('../.env.example', import.meta.url));
const envPath = fileURLToPath(new URL('../.env', import.meta.url));

if (!existsSync(envPath)) {
  await Bun.write(envPath, await Bun.file(examplePath).text());
  console.log('[start] Created .env from .env.example (edit it to use a real provider).');
}

// `rustup-init.exe` does not always add cargo to PATH on Windows.
const cargoBin = `${Bun.env.USERPROFILE ?? Bun.env.HOME ?? ''}/.cargo/bin`;
const separator = process.platform === 'win32' ? ';' : ':';
const currentPath = Bun.env.PATH ?? '';
if (existsSync(cargoBin) && !currentPath.split(separator).includes(cargoBin)) {
  Bun.env.PATH = `${cargoBin}${separator}${currentPath}`;
}

if (Bun.argv.includes('--dry-run')) {
  const maxxHome = Bun.env.RUNEMAX_HOME?.trim() || '~/runemaxx (default)';
  console.log(`[start] Ready · root=${root} · projects=${maxxHome} · mock=${Bun.env.QFLOW_MOCK ?? 'from .env'}`);
  process.exit(0);
}

const child = Bun.spawn([process.execPath, 'run', 'app'], {
  cwd: root,
  stdio: ['inherit', 'inherit', 'inherit'],
  env: { ...Bun.env },
});

process.exit(await child.exited);
