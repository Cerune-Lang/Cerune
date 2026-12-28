'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const {checkResults, requiredJobs} = require('./check-ci-gate.cjs');

function successfulJobs() {
    const jobs = Object.fromEntries(requiredJobs.map(id => [id, {result: 'success'}]));
    jobs['macos-impact'].outputs = {macos: 'run'};
    return jobs;
}

test('all required jobs pass on every trigger and only a PR can omit macOS', () => {
    for (const event of ['push', 'pull_request', 'schedule', 'workflow_dispatch']) {
        const jobs = successfulJobs();
        checkResults(jobs, event);
        jobs['macos-backends'].result = 'skipped';
        assert.throws(() => checkResults(jobs, event), /macos-backends: skipped/);
        jobs['macos-impact'].outputs.macos = 'skip';
        if (event === 'pull_request') checkResults(jobs, event);
        else assert.throws(() => checkResults(jobs, event), /macos-impact:/);
    }
    assert.throws(() => checkResults(successfulJobs(), undefined), /unexpected trigger/);
});

test('a PR must report every job and match its successful macOS decision', () => {
    for (const decision of ['run', 'skip']) {
        const jobs = successfulJobs();
        jobs['macos-impact'].outputs.macos = decision;
        if (decision === 'skip') jobs['macos-backends'].result = 'skipped';
        for (const id of requiredJobs) {
            const error = new RegExp(id + ':');
            const missing = {...jobs};
            delete missing[id];
            assert.throws(() => checkResults(missing, 'pull_request'), error);
            for (const result of ['failure', 'cancelled', 'skipped', 'success', 'unknown', undefined]) {
                if (result === jobs[id].result) continue;
                const changed = {...jobs, [id]: {...jobs[id], result}};
                assert.throws(() => checkResults(changed, 'pull_request'), error);
            }
        }
    }
    assert.throws(() => checkResults({}, 'push'), /no prerequisite jobs/);
    assert.throws(() => checkResults({...successfulJobs(), extra: {result: 'success'}}, 'push'), /unexpected job/);
});

test('a missing or malformed decision fails even when the Mac job ran', () => {
    for (const outputs of [undefined, {}, {macos: ''}, {macos: 'SKIP'}, {macos: false}]) {
        const jobs = successfulJobs();
        jobs['macos-impact'].outputs = outputs;
        assert.throws(() => checkResults(jobs, 'pull_request'), /macos-impact:/);
    }
});

test('weekly and manual CI run separately from master pushes and PRs', () => {
    const workflow = fs.readFileSync(path.join(__dirname, '../.github/workflows/ci.yml'), 'utf8');
    const header = workflow.split(/^jobs:\s*$/m)[0];
    assert.match(header, /^  push:\s+branches:\s+- master\s+pull_request:\s+schedule:\s+- cron: '23 3 \* \* 3'\s+workflow_dispatch:\s+workflow_call:\s*$/m);
    assert.match(header, /group: cerune-ci-\$\{\{ github\.event_name \}\}-\$\{\{ github\.event\.pull_request\.number \|\| github\.ref \}\}/);
    assert.match(header, /cancel-in-progress: true/);
    const impact = workflow.split(/^  macos-impact:\s*$/m)[1].split(/^  [\w-]+:\s*$/m)[0];
    assert.match(impact, /runs-on: ubuntu-24\.04/);
    assert.match(impact, /macos: \$\{\{ steps\.impact\.outputs\.macos \}\}/);
    assert.match(impact, /actions\/checkout@v7\s+with:\s+fetch-depth: 2\s+persist-credentials: false/);
    assert.match(impact, /id: impact\s+run: node scripts\/macos-impact\.cjs/);
    assert.doesNotMatch(impact, /\bif:|continue-on-error:/);
    const mac = workflow.split(/^  macos-backends:\s*$/m)[1].split(/^  [\w-]+:\s*$/m)[0];
    assert.match(mac, /^    needs: macos-impact\s*$/m);
    assert.ok(mac.split(/\r?\n/).includes("    if: ${{ !cancelled() && !(github.event_name == 'pull_request' && needs.macos-impact.result == 'success' && needs.macos-impact.outputs.macos == 'skip') }}"));
});

test('ci-gate depends directly on every other CI job', () => {
    const workflow = fs.readFileSync(path.join(__dirname, '../.github/workflows/ci.yml'), 'utf8');
    const jobs = workflow.split(/^jobs:\s*$/m)[1];
    const names = [...jobs.matchAll(/^  ([\w-]+):\s*$/gm)].map(match => match[1]);
    const gate = jobs.split(/^  ci-gate:\s*$/m)[1].split(/^  [\w-]+:\s*$/m)[0];
    const list = gate.match(/^    needs:\r?\n((?:      - [\w-]+\r?\n)+)/m)[1];
    const needs = [...list.matchAll(/- ([\w-]+)/g)].map(match => match[1]);
    assert.deepEqual(needs.sort(), names.filter(name => name !== 'ci-gate').sort());
    assert.deepEqual([...requiredJobs].sort(), needs);
    assert.ok(gate.split(/\r?\n/).includes("    if: ${{ !cancelled() || github.event_name == 'pull_request' }}"));
    assert.match(gate, /CI_JOB_RESULTS: \$\{\{ toJSON\(needs\) \}\}/);
    assert.match(gate, /run: node scripts\/check-ci-gate\.cjs/);
});

test('Linux and Windows each run the complete Native SQLite comparison once', () => {
    const workflow = fs.readFileSync(path.join(__dirname, '../.github/workflows/ci.yml'), 'utf8');
    for (const os of ['linux', 'windows']) {
        const job = workflow.split('  ' + os + '-backends:')[1].split(/^  [\w-]+:\s*$/m)[0];
        const steps = job.split(/^      - name: /m).filter(s => s.includes('--route native-abi'));
        assert.equal(steps.length, 1, os);
        const [step] = steps;
        assert.match(step, /if: \$\{\{ matrix\.suite == 'cross-io' \}\}/);
        assert.match(job, /- suite: cross-io/);
        assert.deepEqual([...step.matchAll(/--route (native-[a-z]+)/g)].map(m => m[1]),
            ['native-abi', 'native-asm', 'native-obj', 'native-build']);
        assert.match(step, /--route native-obj .* --ssa /);
        assert.match(step, /tcp_blob::native_ project::native_catalog_candidate trace::native_database_trace_matches_hir/);
        if (os === 'windows') assert.match(step, /--test-threads=1/);
    }
});
