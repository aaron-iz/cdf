const { test, after } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const cp = require('node:child_process');
const crypto = require('node:crypto');
const zlib = require('node:zlib');

const root = path.resolve(__dirname, '..', '..');
const work = fs.mkdtempSync(path.join(__dirname, '.work-'));
after(() => fs.rmSync(work, { recursive: true, force: true }));
const bash = process.platform === 'win32' ? 'C:\\Program Files\\Git\\bin\\bash.exe' : 'bash';
const env = { ...process.env, HOME: work, USERPROFILE: work, LOCALAPPDATA: work,
  XDG_CONFIG_HOME: path.join(work, 'config'), CDF_CONFIG: path.join(work, 'cdf.json'),
  TMPDIR: work, TMP: work, TEMP: work };
function run(command, args) {
  return cp.spawnSync(command, args, { cwd: root, env, encoding: 'utf8' });
}
function ps(script, ...args) {
  return run('pwsh', ['-NoLogo', '-NoProfile', '-NonInteractive', '-File',
    path.join(root, ...script.split('\\')), ...args]);
}
function ok(result) {
  assert.equal(result.status, 0, `${result.stdout}\n${result.stderr}`);
}
function fixture(name) {
  const dir = path.join(work, name);
  fs.mkdirSync(dir);
  return dir;
}
function sum(file) {
  return crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');
}
function packageBinary(dir, target, binaryName) {
  const binary = path.join(dir, binaryName);
  fs.writeFileSync(binary, '#!/bin/sh\nprintf "cdf 2.0.0\\n"\n', { mode: 0o755 });
  const output = path.join(dir, 'out');
  ok(ps('scripts\\package.ps1', '-BinaryPath', binary, '-Target', target,
    '-OutputDirectory', output));
  const extension = target.includes('windows') ? 'zip' : 'tar.gz';
  return path.join(output, `cdf-2.0.0-${target}.${extension}`);
}
const nativePath = file => process.platform === 'win32'
  ? file.replace(/\\/g, '/').replace(/^([A-Za-z]):/, (_, drive) => `/${drive.toLowerCase()}`)
  : file;
const scriptPath = file => path.join(root, ...file.split('/'));
const psQuote = value => `'${value.replace(/'/g, "''")}'`;
function symlinkArchive(file) {
  const header = Buffer.alloc(512);
  for (const [offset, value] of [[0, 'cdf'], [100, '0000777'], [108, '0000000'],
    [116, '0000000'], [124, '00000000000'], [136, '00000000000'],
    [148, '        '], [156, '2'], [157, '../outside'], [257, 'ustar'], [263, '00']]) {
    header.write(value, offset);
  }
  const checksum = header.reduce((total, byte) => total + byte, 0);
  header.write(`${checksum.toString(8).padStart(6, '0')}\0 `, 148);
  fs.writeFileSync(file, zlib.gzipSync(Buffer.concat([header, Buffer.alloc(1024)])));
}

test('Windows archive installs only cdf.exe, verifies checksums, and preserves profiles', () => {
  const dir = fixture('windows');
  const archive = packageBinary(dir, 'x86_64-pc-windows-msvc', 'source.exe');
  assert.equal(fs.readFileSync(`${archive}.sha256`, 'utf8').trim(),
    `${sum(archive)}  ${path.basename(archive)}`);
  const destination = path.join(dir, 'bin with spaces');
  const profile = path.join(work, 'Microsoft.PowerShell_profile.ps1');
  fs.writeFileSync(profile, 'unchanged');
  ok(ps('scripts\\install.ps1', '-Archive', archive, '-ChecksumFile', `${archive}.sha256`,
    '-InstallDirectory', destination));
  assert.deepEqual(fs.readdirSync(destination), ['cdf.exe']);
  assert.equal(fs.readFileSync(profile, 'utf8'), 'unchanged');
  assert.notEqual(ps('scripts\\install.ps1', '-Archive', archive,
    '-ChecksumFile', `${archive}.sha256`, '-InstallDirectory', destination).status, 0);
  ok(ps('scripts\\install.ps1', '-Archive', archive, '-ChecksumFile', `${archive}.sha256`,
    '-InstallDirectory', destination, '-Force'));
  fs.appendFileSync(archive, 'tamper');
  assert.notEqual(ps('scripts\\install.ps1', '-Archive', archive,
    '-ChecksumFile', `${archive}.sha256`, '-InstallDirectory', destination, '-Force').status, 0);
});

test('Windows installer rejects unexpected ZIP entries before writing a binary', () => {
  const dir = fixture('badzip');
  fs.writeFileSync(path.join(dir, 'other'), 'unexpected');
  const archive = path.join(dir, 'bad.zip');
  ok(run('pwsh', ['-NoLogo', '-NoProfile', '-NonInteractive', '-Command',
    `Compress-Archive -LiteralPath ${psQuote(path.join(dir, 'other'))} -DestinationPath ${psQuote(archive)}`]));
  const checksums = `${archive}.sha256`;
  fs.writeFileSync(checksums, `${sum(archive)}  bad.zip\n`);
  const destination = path.join(dir, 'bin');
  assert.notEqual(ps('scripts\\install.ps1', '-Archive', archive, '-ChecksumFile', checksums,
    '-InstallDirectory', destination).status, 0);
  assert.equal(fs.existsSync(path.join(destination, 'cdf.exe')), false);
});

test('Windows installer rejects linked ancestors, relative paths, and duplicate checksum entries', () => {
  const dir = fixture('windows-paths');
  const archive = packageBinary(dir, 'aarch64-pc-windows-msvc', 'source.exe');
  const args = ['-Archive', archive, '-ChecksumFile', `${archive}.sha256`];
  fs.mkdirSync(path.join(dir, 'real'));
  fs.symlinkSync(path.join(dir, 'real'), path.join(dir, 'linked'),
    process.platform === 'win32' ? 'junction' : 'dir');
  assert.notEqual(ps('scripts\\install.ps1', ...args, '-InstallDirectory',
    path.join(dir, 'linked', 'bin')).status, 0);
  assert.notEqual(ps('scripts\\install.ps1', ...args, '-InstallDirectory', 'relative-bin').status, 0);
  assert.equal(fs.existsSync(path.join(dir, 'real', 'bin')), false);
  fs.appendFileSync(`${archive}.sha256`, fs.readFileSync(`${archive}.sha256`));
  assert.notEqual(ps('scripts\\install.ps1', ...args, '-InstallDirectory', path.join(dir, 'bin')).status, 0);
});

test('POSIX installer handles spaces, refuses overwrite/tampering, and never modifies profiles', () => {
  const dir = fixture('posix');
  const archive = packageBinary(dir, 'x86_64-unknown-linux-musl', 'source');
  const destination = path.join(dir, 'bin with spaces');
  const profile = path.join(work, '.profile');
  fs.writeFileSync(profile, 'unchanged');
  const args = [nativePath(scriptPath('scripts/install.sh')), '--archive', nativePath(archive),
    '--checksums', nativePath(`${archive}.sha256`), '--bin-dir', nativePath(destination)];
  ok(run(bash, args));
  assert.deepEqual(fs.readdirSync(destination), ['cdf']);
  assert.equal(fs.readFileSync(profile, 'utf8'), 'unchanged');
  assert.notEqual(run(bash, args).status, 0);
  ok(run(bash, [...args, '--force']));
  fs.appendFileSync(archive, 'tamper');
  assert.notEqual(run(bash, [...args, '--force']).status, 0);
});

test('POSIX installer rejects symlink payload and linked destination ancestors', () => {
  const dir = fixture('links');
  const shellDir = nativePath(dir);
  symlinkArchive(path.join(dir, 'bad.tar.gz'));
  fs.writeFileSync(path.join(dir, 'bad.sha256'), `${sum(path.join(dir, 'bad.tar.gz'))}  bad.tar.gz\n`);
  const args = [nativePath(scriptPath('scripts/install.sh')), '--archive',
    `${shellDir}/bad.tar.gz`, '--checksums', `${shellDir}/bad.sha256`,
    '--bin-dir', `${shellDir}/bin`];
  assert.notEqual(run(bash, args).status, 0);
  assert.equal(fs.existsSync(path.join(dir, 'bin', 'cdf')), false);
  const archive = packageBinary(dir, 'aarch64-unknown-linux-musl', 'source');
  fs.mkdirSync(path.join(dir, 'real'));
  fs.symlinkSync(path.join(dir, 'real'), path.join(dir, 'linked'),
    process.platform === 'win32' ? 'junction' : 'dir');
  assert.notEqual(run(bash, [args[0], '--archive', nativePath(archive), '--checksums',
    nativePath(`${archive}.sha256`), '--bin-dir', `${shellDir}/linked/bin`]).status, 0);
});

test('POSIX installer rejects traversal payload without creating files', () => {
  const dir = fixture('traversal');
  const shellDir = nativePath(dir);
  fs.writeFileSync(path.join(dir, 'cdf'), 'payload');
  const transform = process.platform === 'darwin' ? "-s ',^,../,'" : "--transform='s,^,../,'";
  ok(run(bash, ['-c', `cd "$1" && tar -czf traversal.tar.gz ${transform} cdf`, 'test', shellDir]));
  fs.writeFileSync(path.join(dir, 'sums'), `${sum(path.join(dir, 'traversal.tar.gz'))}  traversal.tar.gz\n`);
  assert.notEqual(run(bash, [nativePath(scriptPath('scripts/install.sh')), '--archive',
    `${shellDir}/traversal.tar.gz`, '--checksums', `${shellDir}/sums`,
    '--bin-dir', `${shellDir}/bin`]).status, 0);
  assert.equal(fs.existsSync(path.join(dir, 'bin')), false);
});

test('manifest rendering requires complete real checksums and HTTPS artifact URLs', () => {
  const dir = fixture('manifests');
  const targets = ['x86_64-pc-windows-msvc', 'aarch64-pc-windows-msvc',
    'x86_64-apple-darwin', 'aarch64-apple-darwin',
    'x86_64-unknown-linux-musl', 'aarch64-unknown-linux-musl'];
  const manifest = path.join(dir, 'SHA256SUMS');
  const output = path.join(dir, 'rendered');
  const args = ['-Checksums', manifest, '-BaseUrl', 'https://example.org/cdf/v2.0.0',
    '-OutputDirectory', output];
  fs.writeFileSync(manifest, '');
  assert.notEqual(ps('scripts\\render-manifests.ps1', ...args).status, 0);
  const entries = targets.map((target, i) => {
    const bytes = Buffer.from(`real archive fixture ${i}`);
    const hash = crypto.createHash('sha256').update(bytes).digest('hex');
    const name = `cdf-2.0.0-${target}.${target.includes('windows') ? 'zip' : 'tar.gz'}`;
    fs.writeFileSync(path.join(dir, name), bytes);
    return `${hash}  ${name}`;
  });
  fs.writeFileSync(manifest, entries.join('\n'));
  ok(ps('scripts\\render-manifests.ps1', ...args));
  const formula = fs.readFileSync(path.join(output, 'cdf.rb'), 'utf8');
  const winget = fs.readFileSync(path.join(output, 'cdf.installer.yaml'), 'utf8');
  assert.match(formula, /version "2\.0\.0"/);
  assert.match(formula, new RegExp(entries[2].slice(0, 64)));
  assert.match(winget, /PackageVersion: 2\.0\.0/);
  assert.match(winget, new RegExp(entries[0].slice(0, 64).toUpperCase()));
  assert.doesNotMatch(formula + winget, /@@[A-Z_]+@@/);
  assert.notEqual(ps('scripts\\render-manifests.ps1', ...args.map(v =>
    v === 'https://example.org/cdf/v2.0.0' ? 'http://example.org' : v)).status, 0);
  fs.appendFileSync(path.join(dir, entries[0].slice(66)), 'tamper');
  assert.notEqual(ps('scripts\\render-manifests.ps1', ...args).status, 0);
});

test('Debian builder has a runnable isolated metadata/payload test', t => {
  const result = run(bash, [nativePath(scriptPath('scripts/tests/deb.test.sh'))]);
  // dpkg-deb is tested on native Linux CI, never installed on the developer machine.
  if (result.status === 77) return t.skip('dpkg-deb unavailable; native Linux CI covers this');
  ok(result);
});

test('real native binary survives packaging, relocation, and CLI smoke checks', t => {
  if (!process.env.CDF_TEST_BINARY) return t.skip('Set CDF_TEST_BINARY to a built native cdf binary');
  const dir = fixture('real-binary');
  const windows = process.platform === 'win32';
  const arch = process.arch === 'arm64' ? 'aarch64' : 'x86_64';
  const target = `${arch}-${windows ? 'pc-windows-msvc'
    : process.platform === 'darwin' ? 'apple-darwin' : 'unknown-linux-musl'}`;
  const out = path.join(dir, 'archives');
  ok(ps('scripts\\package.ps1', '-BinaryPath', path.resolve(process.env.CDF_TEST_BINARY),
    '-Target', target, '-OutputDirectory', out));
  const archive = path.join(out, `cdf-2.0.0-${target}.${windows ? 'zip' : 'tar.gz'}`);
  const destination = path.join(dir, 'installed with spaces');
  if (windows) {
    ok(ps('scripts\\install.ps1', '-Archive', archive, '-ChecksumFile', `${archive}.sha256`,
      '-InstallDirectory', destination));
  } else {
    ok(run(bash, [nativePath(scriptPath('scripts/install.sh')), '--archive', nativePath(archive),
      '--checksums', nativePath(`${archive}.sha256`), '--bin-dir', nativePath(destination)]));
  }
  ok(ps('scripts\\smoke.ps1', '-BinaryPath', path.join(destination, windows ? 'cdf.exe' : 'cdf')));
});
