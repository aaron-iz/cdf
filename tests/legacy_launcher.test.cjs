const assert = require('node:assert/strict');
const { spawnSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');

const root = path.resolve(__dirname, '..');
const binary = process.env.CDF_TEST_BINARY
  || path.join(root, 'target', 'debug', process.platform === 'win32' ? 'cdf.exe' : 'cdf');

function run(args, config, overrides = {}) {
  const env = { ...process.env, CDF_BINARY: binary, CDF_CONFIG: config, ...overrides };
  delete env.CDF_SHELL_FILE;
  return spawnSync(process.execPath, [path.join(root, 'index.js'), ...args], {
    encoding: 'utf8',
    env,
  });
}

test('previously installed Node entry point forwards the native CLI', (t) => {
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'cdf-legacy-'));
  t.after(() => fs.rmSync(temp, { recursive: true, force: true }));
  const config = path.join(temp, 'favorites.json');
  const version = run(['--version'], config);
  assert.equal(version.status, 0, version.stderr);
  assert.match(version.stdout, /^cdf 2\.0\.0/);
  const added = run(['add', 'legacy', temp], config);
  assert.equal(added.status, 0, added.stderr);
  const listed = run(['list', '--json'], config);
  assert.equal(listed.status, 0, listed.stderr);
  assert.equal(JSON.parse(listed.stdout)[0].name, 'legacy');
  const selected = run(['path', '1'], config);
  assert.equal(selected.status, 0, selected.stderr);
  assert.equal(selected.stdout, JSON.parse(listed.stdout)[0].path);
  assert.equal(selected.stderr, '');
});

test('legacy picker and invalid commands preserve native failures', (t) => {
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'cdf-legacy-'));
  t.after(() => fs.rmSync(temp, { recursive: true, force: true }));
  const config = path.join(temp, 'favorites.json');
  for (const args of [[], ['not-a-command']]) {
    const result = run(args, config);
    assert.equal(result.status, args.length === 0 ? 1 : 2);
    assert.equal(result.stdout, '');
    assert.doesNotMatch(result.stderr, /MODULE_NOT_FOUND/);
  }
  assert.match(run([], config).stderr, /terminal/);
});

test('missing native binary reports a build instruction instead of a Node module error', (t) => {
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'cdf-legacy-'));
  t.after(() => fs.rmSync(temp, { recursive: true, force: true }));
  const result = run(['--version'], path.join(temp, 'favorites.json'), {
    CDF_BINARY: path.join(temp, 'missing-cdf-binary'),
  });
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /cargo build --release/);
  assert.doesNotMatch(result.stderr, /MODULE_NOT_FOUND/);
});
