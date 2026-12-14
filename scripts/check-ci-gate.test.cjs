'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const {checkResults} = require('./check-ci-gate.cjs');

test('only completed successful jobs pass the gate', () => {
    const passed = {result: 'success'};
    checkResults({rust: passed, linux: passed});
    for (const result of ['failure', 'cancelled', 'skipped', 'unknown', undefined]) {
        assert.throws(() => checkResults({rust: passed, linux: {result}}), /linux:/);
    }
    assert.throws(() => checkResults({}), /no prerequisite jobs/);
});

test('ci-gate depends directly on every other CI job', () => {
    const workflow = fs.readFileSync(path.join(__dirname, '../.github/workflows/ci.yml'), 'utf8');
    const jobs = workflow.split(/^jobs:\s*$/m)[1];
    const names = [...jobs.matchAll(/^  ([\w-]+):\s*$/gm)].map(match => match[1]);
    const gate = jobs.split(/^  ci-gate:\s*$/m)[1].split(/^  [\w-]+:\s*$/m)[0];
    const list = gate.match(/^    needs:\r?\n((?:      - [\w-]+\r?\n)+)/m)[1];
    const needs = [...list.matchAll(/- ([\w-]+)/g)].map(match => match[1]);
    assert.deepEqual(needs.sort(), names.filter(name => name !== 'ci-gate').sort());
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
