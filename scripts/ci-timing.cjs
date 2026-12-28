'use strict';

// Compare complete first attempts. A partial rerun has a different job set
// and its updated_at also includes the delay before the rerun.
const assert = require('node:assert/strict');
const {execFileSync} = require('node:child_process');

function fetchRun(id) {
    assert.match(id, /^[1-9]\d*$/, 'expected an Actions run ID');
    const url = 'repos/Cerune-Lang/Cerune/actions/runs/' + id;
    const api = (...args) => JSON.parse(execFileSync('gh', ['api', ...args],
        {encoding: 'utf8', maxBuffer: 32 * 1024 * 1024}));
    const run = api(url);
    const pages = api('--paginate', '--slurp', url + '/jobs?per_page=100');
    run.jobs = pages.flatMap(page => page.jobs);
    assert.equal(run.jobs.length, pages[0].total_count, 'incomplete job list');
    return run;
}

function seconds(start, end) {
    const n = (Date.parse(end) - Date.parse(start)) / 1000;
    assert(n >= 0, 'missing or reversed timestamps');
    return n;
}

function summarize(run) {
    assert.equal(run.path, '.github/workflows/ci.yml', 'expected the CI workflow');
    assert.equal(run.run_attempt, 1, 'select a first attempt');
    assert.equal(run.conclusion, 'success', 'expected a successful run');
    const names = new Set(run.jobs.map(job => job.name));
    assert(names.size && names.size === run.jobs.length, 'empty or duplicate jobs');
    const skipped = run.jobs.filter(job => job.conclusion === 'skipped').map(job => job.name);
    if (skipped.length) {
        assert.deepEqual(skipped, ['macOS / Apple Silicon'], 'unexpected skipped jobs');
        assert.equal(run.event, 'pull_request', 'only PRs can skip macOS');
        // ci-gate checks the decision against the actual result. Both jobs
        // must have succeeded, like every other job we include below.
        assert(names.has('macos-impact') && names.has('ci-gate'), 'unverified macOS skip');
    }
    const jobs = run.jobs.filter(job => job.conclusion !== 'skipped').map(job => {
        assert.equal(job.conclusion, 'success', job.name);
        return {
            name: job.name,
            wait: seconds(job.created_at, job.started_at),
            elapsed: seconds(job.started_at, job.completed_at),
        };
    }).sort((a, b) => a.name.localeCompare(b.name));
    const waits = jobs.map(j => j.wait).sort((a, b) => a - b);
    const middle = Math.floor(jobs.length / 2);
    return {
        id: run.id, commit: run.head_sha, event: run.event,
        wall: seconds(run.created_at, run.updated_at),
        jobSeconds: jobs.reduce((sum, j) => sum + j.elapsed, 0),
        medianWait: (waits[middle] + waits[Math.floor((jobs.length - 1) / 2)]) / 2,
        longest: jobs.reduce((a, b) => a.elapsed >= b.elapsed ? a : b),
        jobs, skipped,
    };
}

function compare(before, after) {
    const a = summarize(before), b = summarize(after);
    assert.equal(a.event, b.event, 'select the same trigger');
    assert.deepEqual(a.skipped, b.skipped, 'job inventory changed');
    assert.deepEqual(a.jobs.map(j => j.name), b.jobs.map(j => j.name), 'job inventory changed');
    return {before: a, after: b, wallSecondsSaved: a.wall - b.wall, jobSecondsSaved: a.jobSeconds - b.jobSeconds};
}

if (require.main === module) {
    const ids = process.argv.slice(2);
    assert.equal(ids.length, 2, 'usage: node scripts/ci-timing.cjs BEFORE_ID AFTER_ID');
    console.log(JSON.stringify(compare(...ids.map(fetchRun)), null, 2));
}
module.exports = {summarize, compare};
