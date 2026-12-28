'use strict';

const requiredJobs = [
    'rust', 'linux-backends', 'lean-verification', 'windows-backends', 'macos-impact',
    'macos-backends', 'host-call-probe', 'subprocess-os-probe', 'process-runtime-bundle',
];

function checkResults(jobs, event) {
    if (!['pull_request', 'push', 'schedule', 'workflow_dispatch'].includes(event)) {
        throw new Error('CI reported an unexpected trigger');
    }
    if (!jobs || typeof jobs !== 'object' || Array.isArray(jobs) || !Object.keys(jobs).length) {
        throw new Error('CI reported no prerequisite jobs');
    }
    const problems = [];
    const impact = jobs['macos-impact'];
    const decision = impact?.outputs?.macos;
    const skipMac = event === 'pull_request' && impact?.result === 'success' && decision === 'skip';
    if (decision !== 'run' && !skipMac) {
        problems.push('macos-impact: missing or invalid decision for ' + event);
    }
    for (const id of requiredJobs) {
        const expected = id === 'macos-backends' && skipMac ? 'skipped' : 'success';
        const result = jobs[id]?.result;
        if (result !== expected) {
            problems.push(id + ': ' + (result ?? 'missing') + ' (expected ' + expected + ')');
        }
    }
    for (const id of Object.keys(jobs)) {
        if (!requiredJobs.includes(id)) problems.push(id + ': unexpected job');
    }
    if (problems.length) throw new Error(problems.join(', '));
}

if (require.main === module) {
    checkResults(JSON.parse(process.env.CI_JOB_RESULTS), process.env.GITHUB_EVENT_NAME);
}

module.exports = {checkResults, requiredJobs};
