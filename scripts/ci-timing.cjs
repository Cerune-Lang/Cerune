'use strict';

// Compare complete first attempts. A partial rerun has a different job set
// and its updated_at also includes the delay before the rerun.
const assert = require('node:assert/strict');
const {execFileSync} = require('node:child_process');

function fetchRun(id, allAttempts = false) {
    assert.match(id, /^[1-9]\d*$/, 'expected an Actions run ID');
    const url = 'repos/Cerune-Lang/Cerune/actions/runs/' + id;
    const api = (...args) => JSON.parse(execFileSync('gh', ['api', ...args],
        {encoding: 'utf8', maxBuffer: 32 * 1024 * 1024}));
    const run = api(url);
    // Large histories include every step in every attempt. For run 52335559770
    // pages of 100 returned HTTP 502, but 25 returned all 112 records.
    const query = allAttempts ? 'filter=all&per_page=25' : 'per_page=100';
    run.jobs = collectJobs(api('--paginate', '--slurp', url + '/jobs?' + query));
    return run;
}

function collectJobs(pages) {
    const total = pages[0]?.total_count;
    const jobs = pages.flatMap(page => page.jobs);
    assert.equal(jobs.length, total, 'incomplete job list');
    assert(pages.every(p => p.total_count === total), 'job count changed during collection');
    assert.equal(new Set(jobs.map(j => j.id)).size, total, 'duplicate job across pages');
    return jobs;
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

// GitHub can report started_at = created_at while a job is still queued.
// Measure to the first recorded step, keeping each attempt independent.
function queueReport(run, cutoff) {
    const jobs = run.jobs.map(job => {
        const first = (job.steps ?? [])
            .filter(step => step.started_at && step.conclusion !== 'skipped'
                && (step.status === 'in_progress' || step.status === 'completed'))
            .map(step => step.started_at).sort()[0];
        const done = job.status === 'completed';
        const end = first ?? (done ? job.completed_at : cutoff);
        // A partial retry may carry over steps completed before this job was created.
        const measured = job.conclusion !== 'skipped' && Date.parse(end) >= Date.parse(job.created_at);
        return {
            id: job.id, attempt: job.run_attempt, name: job.name,
            status: job.status, conclusion: job.conclusion,
            runnerReported: Boolean(job.runner_name), createdAt: job.created_at, endAt: end,
            until: first ? 'first-step' : done ? 'completion' : 'cutoff',
            elapsedSeconds: measured ? seconds(job.created_at, end) : null,
        };
    }).sort((a, b) => a.attempt - b.attempt || a.id - b.id);
    return {id: run.id, commit: run.head_sha, cutoff, jobs};
}

if (require.main === module) {
    const ids = process.argv.slice(2);
    assert.equal(ids.length, 2, 'usage: node scripts/ci-timing.cjs BEFORE_ID AFTER_ID | --queue RUN_ID');
    const result = ids[0] === '--queue'
        ? queueReport(fetchRun(ids[1], true), new Date().toISOString())
        : compare(...ids.map(id => fetchRun(id)));
    console.log(JSON.stringify(result, null, 2));
}
module.exports = {summarize, compare, queueReport, collectJobs};
