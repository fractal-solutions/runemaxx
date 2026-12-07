import { createWriteStream, existsSync, mkdirSync, rmSync, chmodSync, renameSync, readdirSync } from 'node:fs';
import { promises as fs } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import https from 'node:https';
import { pipeline } from 'node:stream/promises';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const pkgPath = path.join(__dirname, '..', 'package.json');
const pkg = JSON.parse(await fs.readFile(pkgPath, 'utf8'));

const REPO = 'fractal-solutions/runemaxx';
const VERSION = pkg.version;
const TAG = pkg.releaseTag || `v${VERSION}`;

function assetFor(platform, arch) {
  if (platform === 'win32' && arch === 'x64') return { name: `Maxx-${TAG}-windows-x64.zip`, ext: 'zip', bin: 'runemaxx.exe', agent: 'maxx-agent.exe' };
  if (platform === 'darwin' && arch === 'arm64') return { name: `Maxx-${TAG}-macos-arm64.tar.gz`, ext: 'tar.gz', bin: 'runemaxx', agent: 'maxx-agent' };
  if (platform === 'linux' && arch === 'x64') return { name: `Maxx-${TAG}-linux-x64.tar.gz`, ext: 'tar.gz', bin: 'runemaxx', agent: 'maxx-agent' };
  return null;
}

function download(url, dest, redirects = 0, headers = {}) {
  if (redirects > 5) throw new Error(`Too many redirects: ${url}`);
  return new Promise((resolve, reject) => {
    https.get(url, { headers: { 'User-Agent': 'maxxcode-npm-installer', ...headers } }, (res) => {
      if ([301, 302, 303, 307, 308].includes(res.statusCode) && res.headers.location) {
        res.resume();
        const nextHeaders = res.headers.location.includes('github.com') ? headers : {};
        resolve(download(res.headers.location, dest, redirects + 1, nextHeaders));
        return;
      }
      if (res.statusCode !== 200) {
        res.resume();
        reject(new Error(`Download failed (${res.statusCode}) for ${url}`));
        return;
      }
      const out = createWriteStream(dest);
      pipeline(res, out).then(resolve, reject);
    }).on('error', reject);
  });
}

function extract(archive, dest, ext) {
  mkdirSync(dest, { recursive: true });
  if (ext === 'zip') {
    const r = spawnSync('powershell', ['-NoProfile', '-Command', `Expand-Archive -LiteralPath '${archive.replace(/'/g, "''")}' -DestinationPath '${dest.replace(/'/g, "''")}' -Force`], { stdio: 'inherit' });
    if (r.status !== 0) throw new Error('Failed to extract zip with PowerShell Expand-Archive.');
    return;
  }
  const r = spawnSync('tar', ['-xzf', archive, '-C', dest], { stdio: 'inherit' });
  if (r.status !== 0) throw new Error('Failed to extract tar.gz with tar.');
}

async function main() {
  const asset = assetFor(process.platform, process.arch);
  if (!asset) {
    console.warn(`[maxxcode] No prebuilt release for ${process.platform}/${process.arch}. Skipping binary install.`);
    console.warn('[maxxcode] Supported: win32/x64, darwin/arm64, linux/x64.');
    return;
  }

  const vendorDir = path.join(__dirname, '..', 'vendor');
  const installDir = path.join(vendorDir, 'Maxx');
  const metaPath = path.join(vendorDir, 'install.json');
  const binPath = path.join(installDir, asset.bin);

  if (existsSync(metaPath) && existsSync(binPath)) {
    try {
      const meta = JSON.parse(await fs.readFile(metaPath, 'utf8'));
      if (meta.version === VERSION && meta.asset === asset.name) {
        console.log(`[maxxcode] Maxx ${VERSION} already installed.`);
        return;
      }
    } catch { /* reinstall */ }
  }

  const url = `https://github.com/${REPO}/releases/download/${TAG}/${asset.name}`;
  const tmpDir = path.join(vendorDir, '.tmp');
  rmSync(tmpDir, { recursive: true, force: true });
  mkdirSync(tmpDir, { recursive: true });
  const archivePath = path.join(tmpDir, asset.name);

  const token = process.env.GITHUB_TOKEN || process.env.GH_TOKEN || process.env.MAXX_GITHUB_TOKEN || '';
  const headers = token ? { Authorization: `Bearer ${token}` } : {};
  console.log(`[maxxcode] Downloading ${asset.name} (${TAG})...`);
  await download(url, archivePath, 0, headers);

  console.log('[maxxcode] Extracting...');
  rmSync(installDir, { recursive: true, force: true });
  const extractDir = path.join(tmpDir, 'extract');
  rmSync(extractDir, { recursive: true, force: true });
  extract(archivePath, extractDir, asset.ext);

  function findBin(dir, depth = 0) {
    if (depth > 2) return null;
    const candidate = path.join(dir, asset.bin);
    if (existsSync(candidate)) return candidate;
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      if (!entry.isDirectory()) continue;
      const found = findBin(path.join(dir, entry.name), depth + 1);
      if (found) return found;
    }
    return null;
  }

  const foundBin = findBin(extractDir);
  if (!foundBin) {
    throw new Error(`Expected binary not found after extract: ${asset.bin}`);
  }

  const foundDir = path.dirname(foundBin);
  rmSync(installDir, { recursive: true, force: true });
  mkdirSync(path.dirname(installDir), { recursive: true });
  // If the binary is inside a directory named Maxx (or the found dir is the bundle), move it into place.
  if (path.basename(foundDir).toLowerCase() === 'maxx') {
    renameSync(foundDir, installDir);
  } else {
    // Flat archive: move the extracted contents into installDir.
    mkdirSync(installDir, { recursive: true });
    for (const entry of readdirSync(foundDir)) {
      renameSync(path.join(foundDir, entry), path.join(installDir, entry));
    }
  }

  if (!existsSync(binPath)) {
    throw new Error(`Expected binary not found after install: ${binPath}`);
  }

  if (process.platform !== 'win32') {
    chmodSync(binPath, 0o755);
    const agentPath = path.join(installDir, asset.agent);
    if (existsSync(agentPath)) chmodSync(agentPath, 0o755);
  }

  await fs.writeFile(metaPath, JSON.stringify({ version: VERSION, tag: TAG, asset: asset.name, platform: process.platform, arch: process.arch }, null, 2));
  rmSync(tmpDir, { recursive: true, force: true });
  console.log(`[maxxcode] Installed Maxx ${VERSION}. Run 'maxxcode' to launch.`);
}

main().catch((err) => {
  console.error(`[maxxcode] Install failed: ${err.message}`);
  console.error('[maxxcode] You can manually download a release from https://github.com/fractal-solutions/runemaxx/releases');
  process.exit(1);
});
