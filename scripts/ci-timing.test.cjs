'use strict';

const assert = require('node:assert/strict');
const {test} = require('node:test');
const {compare, summarize} = require('./ci-timing.cjs');

function sample() {
    const at = s => new Date(1000 * s).toISOString();
    const job = (name, created, start, end) => ({
        name, created_at: at(created), started_at: at(start), completed_at: at(end), conclusion: 'success',
    });
    return {
        path: '.github/workflows/ci.yml', event: 'push', conclusion: 'success', run_attempt: 1,
        created_at: at(0), updated_at: at(42),
        jobs: [job('a', 0, 4, 35), job('b', 0, 6, 33), job('ci-gate', 35, 36, 40)],
    };
}

test('overlapping jobs and a late gate have independent clocks', () => {
    const r = sample();
    const a = summarize(r);
    assert.equal(a.wall, 42);
    assert.equal(a.jobSeconds, 62);
    assert.equal(a.medianWait, 4);
    assert.equal(a.longest.name, 'a');
    assert.equal(a.jobs.find(j => j.name === 'ci-gate').wait, 1);
    r.jobs.pop();
    assert.equal(summarize(r).medianWait, 5);
});

test('compare PRs only with the same approved Mac omission', () => {
    function pr() {
        const r = sample();
        r.event = 'pull_request';
        r.jobs.push({...r.jobs[0], name: 'macos-impact'});
        r.jobs.push({name: 'macOS / Apple Silicon', conclusion: 'skipped'});
        return r;
    }
    const {after} = compare(pr(), pr());
    assert.deepEqual(after.skipped, ['macOS / Apple Silicon']);
    assert.equal(after.jobs.length, 4);
    assert.equal(after.jobSeconds, 93);
    assert.equal(after.medianWait, 4);
    const all = pr();
    all.jobs[4] = {...all.jobs[0], name: 'macOS / Apple Silicon'};
    assert.throws(() => compare(pr(), all), /inventory/);
    const missing = pr();
    missing.jobs.pop();
    assert.throws(() => compare(pr(), missing), /inventory/);
    for (const change of [
        r => r.event = 'push', r => r.jobs.splice(2, 1), r => r.jobs.splice(3, 1),
        r => r.jobs[2].conclusion = 'failure', r => r.jobs[3].conclusion = 'cancelled',
        r => r.jobs[4].name = 'Linux / core', r => r.jobs.push(r.jobs[4]),
        r => r.jobs[0].conclusion = 'skipped', r => r.jobs.push(all.jobs[4]),
    ]) {
        const r = pr();
        change(r);
        assert.throws(() => summarize(r));
    }
});

test('comparison handles reordered jobs and slower runs', () => {
    const b = sample();
    b.jobs.reverse();
    b.updated_at = new Date(45000).toISOString();
    assert.equal(compare(sample(), b).wallSecondsSaved, -3);
});

test('reject partial, mismatched, unsuccessful or malformed samples', () => {
    for (const change of [
        r => r.jobs.pop(), r => r.jobs.push(r.jobs[0]), r => r.run_attempt++,
        r => r.conclusion = 'failure', r => r.jobs[0].conclusion = 'skipped',
        r => r.event = 'pull_request', r => r.path = 'release.yml',
        r => r.jobs[0].started_at = null, r => r.jobs[1].completed_at = r.created_at,
    ]) {
        const r = sample();
        change(r);
        assert.throws(() => compare(sample(), r));
    }
});
