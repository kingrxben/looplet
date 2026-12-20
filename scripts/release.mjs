#!/usr/bin/env node
// Builds a Looplet installer that already includes FFmpeg, so users only download and run one file.
//
//   pnpm release              -> fetch FFmpeg for this machine + build the installer
//   pnpm release --fetch-only -> only download FFmpeg into src-tauri/binaries/
//
// TARGET=<rust target triple> picks another architecture (e.g. x86_64-apple-darwin).
// Downloads happen only here, at build time. The Looplet app itself never connects to the internet.

import { execFileSync, spawnSync } from 'node:child_process';
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const binDir = join(root, 'src-tauri', 'binaries');

const SOURCES = {
  'x86_64-pc-windows-msvc':
    'https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip',
  'aarch64-apple-darwin': 'https://ffmpeg.martin-riedl.de/redirect/latest/macos/arm64/release/ffmpeg.zip',
  'x86_64-apple-darwin': 'https://ffmpeg.martin-riedl.de/redirect/latest/macos/amd64/release/ffmpeg.zip',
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
  const url = SOURCES[triple];
  if (!url) throw new Error(`No hay FFmpeg configurado para ${triple}. Añádelo en scripts/release.mjs.`);

  console.log(`Descargando FFmpeg para ${triple}...\n  ${url}`);
  const res = await fetch(url, { redirect: 'follow' });
  if (!res.ok) throw new Error(`Descarga fallida (${res.status}) desde ${url}`);

  const work = mkdtempSync(join(tmpdir(), 'looplet-ffmpeg-'));
  try {
    const zip = join(work, 'ffmpeg.zip');
    writeFileSync(zip, Buffer.from(await res.arrayBuffer()));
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
