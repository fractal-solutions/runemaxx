# maxxcode

Install and launch [Maxx](https://github.com/fractal-solutions/runemaxx), a native desktop coding agent, via npm.

This package downloads the matching Maxx release binary from GitHub Releases on install, then provides a `maxxcode` command to launch it.

## Install

```bash
npm install -g --allow-scripts=maxxcode maxxcode
```

`--allow-scripts=maxxcode` is required on npm 11.17+ because install scripts are blocked by default. On older npm versions use:

```bash
npm install -g maxxcode
```

Bun global installs also work, but the package must be trusted so its postinstall can download the binary:

```bash
bun add -g maxxcode
bun pm -g trust maxxcode
```

## Usage

```bash
maxxcode
```

This launches the Maxx desktop app. `maxx-agent` is bundled alongside it internally; you do not need to run it directly.

## Supported platforms

- `win32/x64`
- `darwin/arm64`
- `linux/x64`

These match the current GitHub Release assets.

## How it works

1. On `postinstall`, the package detects your platform/arch.
2. It downloads the corresponding `Maxx-v<version>-<platform>.<ext>` asset from [GitHub Releases](https://github.com/fractal-solutions/runemaxx/releases).
3. It extracts the bundle into the package `vendor/` directory.
4. The `maxxcode` command launches `runemaxx` from that bundle.

## Notes

- This installs a **desktop GUI app**, not a CLI coding agent.
- If `postinstall` scripts are disabled, the binary will not be downloaded. On npm 11.17+ install with `npm install -g --allow-scripts=maxxcode maxxcode`. With `--ignore-scripts`, reinstall with scripts enabled or download a release manually.
- **Bun global installs** may block postinstall scripts. If `maxxcode` says the binary is missing, run `bun pm -g trust maxxcode` and reinstall, or run `node <global-maxxcode>/lib/install.js` manually.
- If the release repo is private, set `GITHUB_TOKEN` (or `GH_TOKEN`) with repo access before installing so the installer can download the release asset.
- If download fails, check [Releases](https://github.com/fractal-solutions/runemaxx/releases) and install manually.
- Release integrity checksums are recommended for future hardening; the current installer downloads directly from the GitHub release asset.

## Publishing

By default, the npm package version should match the Maxx release tag (`npm/package.json` version `X.Y.Z` downloads `Maxx-vX.Y.Z-...`). If you need to publish an npm-only fix without a new app release, set `"releaseTag": "vX.Y.Z"` in `npm/package.json` to point the installer at an existing GitHub Release. The installer downloads `Maxx-v<version>-<platform>.<ext>` from [GitHub Releases](https://github.com/fractal-solutions/runemaxx/releases), so the target app release must exist first.

### GitHub Actions (recommended)

1. Add an `NPM_TOKEN` repository secret with npm publish access.
2. Ensure `npm/package.json` version matches the release tag (without the `v` prefix).
3. Publish via `.github/workflows/npm-publish.yml`:
   - **Automatic**: runs when a GitHub Release is published.
   - **Manual**: Actions → "Publish npm package" → Run workflow, provide tag like `v0.1.2`.

The workflow checks out the tag, verifies version/tag match, and runs `npm publish --provenance --access public` from `npm/`.

### Manual publish

```bash
cd npm
npm login
npm pack --dry-run   # verify contents
npm publish --access public
```

Before publishing, confirm the matching GitHub Release assets exist for all supported platforms.

## License

MIT
