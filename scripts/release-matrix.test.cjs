'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const {hosts} = require('./compiler-archive-smoke.cjs');
const {selectMatrix} = require('./release-matrix.cjs');

const full = {include: Object.keys(hosts).map(host => ({
    host, targets: [host], runner: hosts[host][2],
}))};
const workflow = name => fs.readFileSync(path.join(__dirname, '../.github/workflows', name), 'utf8');

test('only an explicit pull request skip omits the Apple build, smoke and installer input', () => {
    for (const event of ['pull_request', 'schedule', 'workflow_dispatch', 'push']) {
        assert.deepEqual(selectMatrix(full, event, 'run'), {matrix: full, targets: ''});
        for (const invalid of [undefined, '', 'false', 'SKIP', 'skipped']) {
            assert.throws(() => selectMatrix(full, event, invalid));
        }
        if (event !== 'pull_request') assert.throws(() => selectMatrix(full, event, 'skip'));
    }
    const {matrix, targets} = selectMatrix(full, 'pull_request', 'skip');
    assert.deepEqual(matrix.include.map(row => row.host).sort(),
        ['aarch64-unknown-linux-gnu', 'x86_64-pc-windows-msvc', 'x86_64-unknown-linux-gnu']);
    assert.deepEqual(targets.split(' '), matrix.include.map(row => '--target=' + row.host));
    assert.equal(full.include.length, 4);
    assert.throws(() => selectMatrix(matrix, 'pull_request', 'skip'));
});

test('local builds and extraction use the same selection while checking the full plan', () => {
    const release = workflow('release.yml');
    const smoke = workflow('compiler-archive-smoke.yml');
    assert.match(release, /fetch-depth: 2[\s\S]*run: node scripts\/macos-impact\.cjs/);
    assert.match(release, /MACOS: \$\{\{ steps\.impact\.outputs\.macos \}\}\s+run: node scripts\/release-matrix\.cjs/);
    assert.match(release, /matrix: \$\{\{ steps\.selection\.outputs\.matrix \}\}/);
    assert.match(release, /matrix: \$\{\{ fromJson\(needs\.plan\.outputs\.matrix\) \}\}/);
    assert.match(release, /compiler-archive-smoke\.yml\s+with:\s+matrix: \$\{\{ needs\.plan\.outputs\.matrix \}\}\s+plan: \$\{\{ needs\.plan\.outputs\.val \}\}/);
    assert.match(release, /DIST_TARGETS: \$\{\{ needs\.plan\.outputs\.targets \}\}/);
    assert.match(release, /"--artifacts=global" \$DIST_TARGETS/);
    assert.match(smoke, /matrix: \$\{\{ fromJSON\(inputs\.matrix\) \}\}/);
    assert.match(smoke, /compiler-archive-smoke\.cjs compiler-plan\.json validate-plan/);
});

test('only a tag push can create, host and publish a release', () => {
    const release = workflow('release.yml');
    assert.match(release, /schedule:\s+- cron: '[^']+'\s+workflow_dispatch:/);
    assert.doesNotMatch(release, /!github\.event\.pull_request/);
    const tag = "github.event_name == 'push' && startsWith(github.ref, 'refs/tags/')";
    assert.ok(release.includes('publishing: ${{ ' + tag + ' }}'));
    assert.ok(release.includes('IS_TAG: ${{ ' + tag + ' }}'));
    assert.ok(release.includes('if [[ "$IS_TAG" == true ]]; then'));
    assert.ok(release.includes('dist host --steps=create --tag="$GITHUB_REF_NAME"'));
    assert.match(release, /verify-tag:\s+if: .*refs\/tags\/.*\s+uses: .\/\.github\/workflows\/ci\.yml/);
    assert.match(release, /  host:\s+needs:\s+- verify-tag/);
    assert.ok(release.includes("if: ${{ success() && needs.plan.outputs.publishing == 'true' && needs.plan.outputs.targets == '' }}"));
    assert.equal(release.match(/contents: write/g).length, 1);
    const announce = release.split(/\n  announce:\s*/)[1];
    assert.match(announce, /contents: write/);
    assert.ok(announce.includes('!cancelled() && ' + tag));
    assert.match(announce, /needs\.host\.result == 'success'/);
    assert.match(announce, /needs\.custom-release-inventory\.result == 'skipped' &&\s+fromJson\(needs\.plan\.outputs\.val\).announcement_is_prerelease/);
    assert.ok(announce.includes('gh release create "$GITHUB_REF_NAME" --verify-tag'));
    assert.match(release, /cancel-in-progress: \$\{\{ github\.event_name == 'pull_request' \}\}/);
});
