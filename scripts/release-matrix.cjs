'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const {validatePlan} = require('./compiler-archive-smoke.cjs');

// The full dist plan stays available for archive and inventory checks.
// Only the scheduled hosts and the global installer inputs can shrink.
function selectMatrix(matrix, event, macos) {
    const limited = event === 'pull_request' && macos === 'skip';
    assert(limited || macos === 'run', 'expected a macOS decision for this event');
    if (!limited) return {matrix, targets: ''};
    const include = matrix.include.filter(row => row.host !== 'aarch64-apple-darwin');
    assert.equal(include.length, matrix.include.length - 1, 'expected one Apple Silicon host');
    return {
        matrix: {include},
        targets: include.map(row => '--target=' + row.host).join(' '),
    };
}

if (require.main === module) {
    const plan = JSON.parse(fs.readFileSync('plan-dist-manifest.json', 'utf8'));
    validatePlan(plan);
    const {matrix, targets} = selectMatrix(plan.ci.github.artifacts_matrix,
        process.env.GITHUB_EVENT_NAME, process.env.MACOS);
    fs.appendFileSync(process.env.GITHUB_OUTPUT, 'matrix=' + JSON.stringify(matrix) + '\ntargets=' + targets + '\n');
    console.log('Compiler builds and smoke tests:', matrix.include.map(row => row.host).join(', '));
}

module.exports = {selectMatrix};
