'use strict';

const assert = require('node:assert/strict');
const {execFileSync} = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const {test} = require('node:test');
const {classifyDiff, decide} = require('./macos-impact.cjs');

const header = ':100644 100644 ' + 'a'.repeat(40) + ' ' + 'b'.repeat(40) + ' M\0';
const diff = (...paths) => Buffer.from(paths.map(file => header + file + '\0').join(''));

test('skip only when every path belongs to a reviewed group', () => {
    const docs = 'docs/design/ci.ja.md';
    assert.equal(classifyDiff(diff(docs, 'README.en.md', 'scripts/ci-timing.cjs',
        'scripts/ci-timing.test.cjs', 'src/runtime/files/directory/windows.rs',
        'src/runtime/process/linux/scope.rs', 'tools/gui/native/src/linux/x11.rs',
        'tests/qbe_windows.rs', 'experiments/timing/registers.rs',
        'experiments/containers/projects.py', 'experiments/k/choose.k')).macos, 'skip');
    for (const file of [
        'unknown', 'Cargo.toml', 'Cargo.lock', 'build.rs', '.cargo/config.toml',
        '.github/workflows/ci.yml', 'scripts/macos-impact.cjs', 'scripts/observe-native.cjs',
        'src/runtime/process.rs', 'src/runtime/process/linux/unknown.rs', 'src/runtime/input/os.rs',
        'src/project/files.rs', 'src/codegen/qbe.rs', 'tools/gui/native/src/font.rs',
        'tools/gui/native/src/macos.rs', 'tools/gui/native/build.rs',
        'tests/ssa_executor.rs', 'tests/support/ffi.rs', 'tests/stdin_routes.rs',
        'tests/support/run_wasm.cjs', 'experiments/images/display.ceru',
        'experiments/timing/measure.ceru', 'experiments/containers/build.rs',
        'experiments/k/Cargo.toml', 'experiments/timing/.cargo/config.toml',
        'docs/design/runtime-roadmap.ja.md', 'docs/design/standard-modules.en.md',
        'docs/../src/untrusted.md', 'docs/a\nb.md', 'docs/space here.md', 'docs/flip\\x.md',
    ]) {
        assert.equal(classifyDiff(diff(docs, file)).macos, 'run', file);
    }
});

test('empty, truncated, malformed, oversized or unusual Git records request verification', () => {
    const file = diff('README.md');
    for (const bytes of [
        diff(), file.subarray(0, -1), Buffer.from(header), Buffer.from('README.md\0'),
        Buffer.from(header.replace(':100644', ':120000') + 'README.md\0'),
        Buffer.from(header.replace(':100644', ':160000') + 'README.md\0'),
        Buffer.from(header + 'docs/\xff.md\0', 'latin1'),
        diff(...Array(513).fill('README.md')), diff('docs/' + 'x'.repeat(1024 * 1024) + '.md'),
    ]) assert.equal(classifyDiff(bytes).macos, 'run');
});

test('only complete pull request events can skip macOS', () => {
    for (const name of ['push', 'pull_request_target', 'merge_group', 'workflow_dispatch', undefined]) {
        assert.equal(decide({GITHUB_EVENT_NAME: name}).macos, 'run');
    }
    assert.equal(decide({GITHUB_EVENT_NAME: 'pull_request'}).macos, 'run');
});

test('a depth-two checkout verifies the event and checks both sides of moves', t => {
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'cerune-macos-'));
    t.after(() => fs.rmSync(tmp, {recursive: true, force: true}));
    const repo = path.join(tmp, 'source');
    fs.mkdirSync(repo);
    const git = (...args) => execFileSync('git', [
        '-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.invalid',
        '-c', 'commit.gpgSign=false', '-c', 'core.hooksPath=disabled-hooks',
        ...args,
    ], {cwd: repo, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe']}).trim();
    git('init', '-b', 'base');
    fs.writeFileSync(path.join(repo, 'shared.rs'), 'source\n');
    fs.writeFileSync(path.join(repo, 'README.md'), 'text\n');
    git('add', '.');
    git('commit', '-m', 'base');
    const base = git('rev-parse', 'HEAD');
    const event = path.join(tmp, 'event.json');
    const env = {GITHUB_EVENT_NAME: 'pull_request', GITHUB_EVENT_PATH: event};
    function merge(branch, from, to) {
        git('switch', '-c', branch, base);
        git('mv', from, to);
        git('commit', '-m', 'move');
        const head = git('rev-parse', 'HEAD');
        git('switch', '-c', 'merge-' + branch, base);
        git('merge', '--no-ff', '-m', 'merge', head);
        env.GITHUB_SHA = git('rev-parse', 'HEAD');
        const pr = {base: {sha: base}, head: {sha: head}, labels: []};
        fs.writeFileSync(event, JSON.stringify({pull_request: pr}));
        return pr;
    }
    const pr = merge('docs', 'README.md', 'README.en.md');
    const checkout = path.join(tmp, 'shallow');
    git('clone', '--no-local', '--depth=2', repo, checkout);
    assert.equal(decide(env, checkout).macos, 'skip');
    const output = path.join(tmp, 'output');
    const summary = path.join(tmp, 'summary');
    fs.writeFileSync(output, 'earlier=1\n');
    execFileSync(process.execPath, [require.resolve('./macos-impact.cjs')], {
        cwd: checkout, env: {...process.env, ...env, GITHUB_OUTPUT: output, GITHUB_STEP_SUMMARY: summary},
    });
    assert.equal(fs.readFileSync(output, 'utf8'), 'earlier=1\nmacos=skip\n');
    const text = fs.readFileSync(summary, 'utf8');
    assert.match(text, /documentation \(2\)/);
    assert.doesNotMatch(text, /README/);
    assert.equal(decide({...env, GITHUB_SHA: base}, checkout).macos, 'run');
    for (const override of [
        {base: pr.head}, {head: pr.base}, {head: {sha: 'invalid'}},
        {labels: undefined}, {labels: [{}]}, {labels: [{name: 'ci:macos'}]},
    ]) {
        fs.writeFileSync(event, JSON.stringify({pull_request: {...pr, ...override}}));
        assert.equal(decide(env, checkout).macos, 'run');
    }
    fs.writeFileSync(event, '{');
    assert.equal(decide(env, checkout).macos, 'run');
    merge('delete-shared', 'shared.rs', 'README.en.md');
    assert.equal(decide(env, repo).macos, 'run');
    merge('add-shared', 'README.md', 'inserted.rs');
    assert.equal(decide(env, repo).macos, 'run');
});
