'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const {check} = require('./check-ci-macos-coverage.cjs');
const root = path.resolve(__dirname, '..');
const workflow = fs.readFileSync(path.join(root, '.github/workflows/ci.yml'), 'utf8');
const names = fs.readdirSync(path.join(root, 'tests'))
  .filter(name => name.endsWith('.rs')).map(name => name.slice(0, -3));
test('current macOS job has a complete explicit inventory', () => {
  const result = check(workflow, names);
  assert.ok(result.covered > 0);
  assert.ok(result.excluded > 0);
});
test('new integration targets require an explicit macOS decision', () => {
  assert.throws(() => check(workflow, [...names, 'new_route_regression']),
    /macOS test inventory changed/);
});
test('removing a macOS integration target fails coverage validation', () => {
  const changed = workflow.replace(/(^  macos-backends:[\s\S]*?) --test aggregate_values\b/m, '$1');
  assert.notEqual(changed, workflow, 'aggregate_values must be present in the macOS test command');
  assert.throws(() => check(changed, names),
    /macOS test inventory changed/);
});
test('stale exclusions cannot silently persist', () => {
  assert.throws(() => check(workflow, names.filter(name => name !== 'qbe_windows')),
    /stale macOS exclusion/);
});
test('SSA keeps the replay profile when the other suites share the runner', () => {
  const changed = workflow.replace(/(name: Verify macOS \/ ssa-replay[\s\S]*?)CARGO_PROFILE_TEST_OPT_LEVEL: "1"/, '$1');
  assert.throws(() => check(changed, names), /optimized test profile/);
});
test('only Apple Silicon is scheduled and the actual architecture is checked', () => {
  assert.throws(() => check(workflow.replace('runs-on: macos-26', 'runs-on: macos-15-intel'), names),
    /Apple Silicon/);
  assert.throws(() => check(workflow.replace('test "$(uname -m)" = arm64', 'true'), names),
    /verify arm64/);
});
test('the four suites keep their logs and cannot silently ignore failures', () => {
  const changed = workflow.replace('tee target/macos-c.log', 'tee target/ignored.log');
  assert.throws(() => check(changed, names), /log missing/);
  assert.throws(() => check(workflow.replace('runs-on: macos-26',
    'runs-on: macos-26\n    continue-on-error: true'), names), /one required job/);
});
