#!/usr/bin/env node
'use strict';

// Keep existing PowerShell profiles working while the native shell wrapper is adopted.
const { spawnSync } = require('node:child_process');
const { existsSync } = require('node:fs');
const path = require('node:path');

const binary = process.env.CDF_BINARY || path.join(
  __dirname, 'target', 'release', process.platform === 'win32' ? 'cdf.exe' : 'cdf',
);

if (!existsSync(binary)) {
  process.stderr.write('cdf: Native binary not found. Run `cargo build --release` in the cdf checkout.\n');
  process.exit(1);
}

const result = spawnSync(binary, process.argv.slice(2), { stdio: 'inherit' });
if (result.error) {
  process.stderr.write(`cdf: Cannot start native binary: ${result.error.message}\n`);
}
process.exit(result.status ?? (result.signal === 'SIGINT' ? 130 : 1));
