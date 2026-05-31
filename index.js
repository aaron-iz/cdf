#!/usr/bin/env node
import { select } from '@inquirer/prompts';
import { readFileSync, existsSync, mkdirSync } from 'fs';
import { join, dirname } from 'path';
import { homedir } from 'os';
import { execSync } from 'child_process';
import { fileURLToPath } from 'url';

const __dirname = dirname(fileURLToPath(import.meta.url));
const DATA_DIR = join(process.env.APPDATA, 'cdf');
const DATA_FILE = join(DATA_DIR, 'favorites.json');

function loadFavorites() {
  if (!existsSync(DATA_FILE)) return [];
  try {
    return JSON.parse(readFileSync(DATA_FILE, 'utf8').replace(/^\uFEFF/, ''));
  } catch {
    return [];
  }
}

const args = process.argv.slice(2);

if (args.includes('--manage')) {
  const scriptPath = join(__dirname, 'manage.ps1');
  try {
    execSync(
      `powershell -NoProfile -ExecutionPolicy Bypass -File "${scriptPath}"`,
      { stdio: 'inherit' }
    );
  } catch { /* window closed */ }
  process.exit(0);
}

const favorites = loadFavorites();

if (favorites.length === 0) {
  process.stderr.write('No favorites yet. Run: cdf --manage\n');
  process.exit(1);
}

const termWidth = process.stdout.columns || 100;

// Build padded choices: name on left, grayed path on right
const choices = favorites.map(f => {
  const name = f.name;
  const path = f.path;
  const available = termWidth - 4; // leave margin
  const gap = Math.max(2, available - name.length - path.length);
  const label = `${name}${' '.repeat(gap)}\x1b[90m${path}\x1b[0m`;
  return { name: label, value: f.path, short: f.name };
});

try {
  const answer = await select(
    {
      message: 'cd to:',
      choices,
      pageSize: 15,
    },
    { output: process.stderr }
  );
  // Write only the path to stdout so the shell function can capture it
  process.stdout.write(answer);
} catch {
  // User cancelled (Ctrl+C)
  process.exit(1);
}
