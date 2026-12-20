#!/usr/bin/env node
// Builds a Looplet installer that already includes FFmpeg, so users only download and run one file.
//
//   pnpm release              -> fetch FFmpeg for this machine + build the installer
//   pnpm release --fetch-only -> only download FFmpeg into src-tauri/binaries/
//
// TARGET=<rust target triple> picks another architecture (e.g. x86_64-apple-darwin).
// Downloads happen only here, at build time. The Looplet app itself never connects to the internet.

import { createHash } from 'node:crypto';
import { execFileSync, spawnSync } from 'node:child_process';
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const binDir = join(root, 'src-tauri', 'binaries');

// FFmpeg 9.1, pinned to exact files. The build fails if a download does not match its SHA-256,
// so a compromised or swapped file can never end up inside a Looplet installer.
// To update: change url + sha256 together (checksums are published next to each file).
const SOURCES = {
  'x86_64-pc-windows-msvc': {
    url: 'https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-essentials_build.zip',
    sha256: 'b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd',
  },
  'aarch64-apple-darwin': {
    url: 'https://ffmpeg.martin-riedl.de/download/macos/arm64/1795207104_9.1/ffmpeg.zip',
    sha256: '1f66e9a690a7f1c9e60b012379f8869c11818d1797f45b21dbb2f2564ba61ae1',
  },
  'x86_64-apple-darwin': {
    url: 'https://ffmpeg.martin-riedl.de/download/macos/amd64/1795212433_9.1/ffmpeg.zip',
    sha256: '35b3d82cccc2c1d644d49d15f5e57eb913a08ef68f798042c90eecec62c51f1e',
  },
};

const BUNDLES = { win: 'nsis', darwin: 'dmg' };

function hostTriple() {
  const out = execFileSync('rustc', ['-vV'], { encoding: 'utf8' });
  return out.match(/^host: (.+)$/m)[1].trim();
}

function findFile(dir, name) {
  for (const entry of readdirSync(dir)) {
    const p = join(dir, entry);
    if (statSync(p).isDirectory()) {
      const found = findFile(p, name);
      if (found) return found;
    } else if (entry === name) {
      return p;
    }
  }
  return null;
}

async function fetchFfmpeg(triple) {
  const isWin = triple.includes('windows');
  const dest = join(binDir, `ffmpeg-${triple}${isWin ? '.exe' : ''}`);
  if (existsSync(dest)) {
    console.log(`FFmpeg ya está en ${dest}`);
    return;
  }
  const source = SOURCES[triple];
  if (!source) throw new Error(`No hay FFmpeg configurado para ${triple}. Añádelo en scripts/release.mjs.`);

  const { url, sha256 } = source;
  console.log(`Descargando FFmpeg para ${triple}...\n  ${url}`);
  const res = await fetch(url, { redirect: 'follow' });
  if (!res.ok) throw new Error(`Descarga fallida (${res.status}) desde ${url}`);
  const data = Buffer.from(await res.arrayBuffer());

  const actual = createHash('sha256').update(data).digest('hex');
  if (actual !== sha256) {
    throw new Error(`SHA-256 incorrecto para ${url}\n  esperado: ${sha256}\n  obtenido: ${actual}\nNo se usará este archivo.`);
  }
  console.log('  SHA-256 verificado.');

  const work = mkdtempSync(join(tmpdir(), 'looplet-ffmpeg-'));
  try {
    const zip = join(work, 'ffmpeg.zip');
    writeFileSync(zip, data);
    // bsdtar extracts zip files on macOS and on Windows 10+.
    execFileSync('tar', ['-xf', zip, '-C', work]);

    const exe = findFile(work, isWin ? 'ffmpeg.exe' : 'ffmpeg');
    if (!exe) throw new Error('El archivo descargado no contiene ffmpeg.');
    mkdirSync(binDir, { recursive: true });
    copyFileSync(exe, dest);
    if (!isWin) chmodSync(dest, 0o755);
    console.log(`FFmpeg listo: ${dest}`);
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

const triple = process.env.TARGET || hostTriple();
await fetchFfmpeg(triple);

if (!process.argv.includes('--fetch-only')) {
  const os = triple.includes('windows') ? 'win' : triple.includes('apple') ? 'darwin' : null;
  const args = ['tauri', 'build', '--config', 'src-tauri/tauri.release.conf.json'];
  if (os) args.push('--bundles', BUNDLES[os]);
  if (process.env.TARGET) args.push('--target', triple);
  const run = spawnSync('pnpm', args, { cwd: root, stdio: 'inherit', shell: process.platform === 'win32' });
  process.exit(run.status ?? 1);
}
