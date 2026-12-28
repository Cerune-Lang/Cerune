'use strict';

const fs = require('node:fs');
const {execFileSync} = require('node:child_process');

const maxBytes = 1024 * 1024;
const maxPaths = 512;

// Review each new source or test against the macOS job before adding it.
// Directory names alone are misleading: tests/modules/time.rs reads measure.ceru.
const groups = {
    'CI timing': [
        /^scripts\/ci-timing(?:\.test)?\.cjs$/,
    ],
    'documentation': [
        /^(?:README(?:\.en)?|ACCESSIBILITY|CODE_OF_CONDUCT|CONTRIBUTING|SECURITY)\.md$/,
        /^docs\/(?:[a-zA-Z0-9_-]+\/)*[a-zA-Z0-9_-][a-zA-Z0-9_.-]*\.md$/,
        /^experiments\/(?:containers|timing|k)\/README(?:\.en)?\.md$/,
    ],
    'Linux or Windows implementation': [
        /^src\/runtime\/(?:files\/directory|process)\/(?:linux|windows)\.rs$/,
        /^src\/runtime\/process\/linux\/(?:configuration|inherit|scope|signal|supervisor|supervisor_main|wire)\.rs$/,
        /^src\/runtime\/process\/windows\/(?:configuration|pipe|scope)\.rs$/,
        /^tools\/gui\/native\/src\/(?:linux|win|linux\/(?:wayland|x11))\.rs$/,
    ],
    'tests outside the macOS suites': [
        /^tests\/(?:qbe_(?:windows|output)|llvm_(?:origins|output|strings)|native_(?:assembly|mir|output|program)|ssa_native)\.rs$/,
    ],
    'standalone experiments': [
        /^experiments\/containers\/(?:(?:checks|compare|engine|object_pair|projects|test_compare)\.py|(?:execute|link|probe|replay|routes)\.sh)$/,
        /^experiments\/k\/(?:choose\.k|(?:choose|for|while)-spec\.k\.in|main\.rs|verify\.py)$/,
        /^experiments\/timing\/(?:(?:allocations|capture|literals|registers)\.rs|registers\.py)$/,
        /^experiments\/timing\/(?:array_stores|copy_swaps|literals|packet_flags|packet_samples|pixels|registers|scanline|string_join|string_range)\.ceru$/,
    ],
};

function groupOf(path) {
    // The module registry test in src/modules.rs reads all four guides.
    if (/^docs\/design\/(?:standard-modules|runtime-roadmap)\.(?:ja|en)\.md$/.test(path)) return;
    for (const [name, patterns] of Object.entries(groups)) {
        if (patterns.some(pattern => pattern.test(path))) return name;
    }
}

function run(reason) {
    return {macos: 'run', reason};
}

function classifyDiff(bytes) {
    if (!bytes.length || bytes.length > maxBytes || bytes.at(-1) !== 0) {
        return run('The change list is empty, oversized or incomplete.');
    }
    // git diff --raw -z returns one header and one path per change with
    // --no-renames. Reject links, submodules and unknown change types.
    const fields = bytes.toString('latin1').split('\0');
    fields.pop();
    if (fields.length % 2 || fields.length > 2 * maxPaths) {
        return run('The change list is malformed or exceeds the path limit.');
    }
    const counts = new Map();
    for (let i = 0; i < fields.length; i += 2) {
        const path = fields[i + 1];
        if (!/^:(?:100(?:644|755) 100(?:644|755)|000000 100(?:644|755)|100(?:644|755) 000000) [a-f0-9]{40} [a-f0-9]{40} [ADM]$/.test(fields[i])
            || /[^a-zA-Z0-9_.\/-]/.test(path)) {
            return run('A file type, change type or path needs full verification.');
        }
        const group = groupOf(path);
        if (!group) return run('At least one change is shared, macOS-specific or outside the reviewed list.');
        counts.set(group, (counts.get(group) || 0) + 1);
    }
    const detail = [...counts].map(([name, count]) => name + ' (' + count + ')').join(', ');
    return {macos: 'skip', reason: 'All changed paths are covered by the reviewed list for ' + detail + '.'};
}

function decide(env = process.env, cwd = process.cwd()) {
    if (env.GITHUB_EVENT_NAME !== 'pull_request') return run('Only pull requests qualify for a skip.');
    try {
        const {pull_request: pr} = JSON.parse(fs.readFileSync(env.GITHUB_EVENT_PATH, 'utf8'));
        if (!Array.isArray(pr?.labels) || pr.labels.some(label => typeof label?.name !== 'string')) {
            return run('The pull request labels could not be verified.');
        }
        if (pr.labels.some(label => label.name.toLowerCase() === 'ci:macos')) {
            return run('The event includes the ci:macos label.');
        }
        const base = pr.base?.sha;
        const head = pr.head?.sha;
        const merge = env.GITHUB_SHA;
        if (![base, head, merge].every(sha => typeof sha === 'string' && /^[a-f0-9]{40}$/.test(sha))) {
            return run('Missing or invalid commit IDs.');
        }
        const git = (...args) => execFileSync('git', ['--no-replace-objects', ...args], {
            cwd, maxBuffer: maxBytes, timeout: 10000, stdio: ['ignore', 'pipe', 'ignore'],
        });
        const parents = git('rev-list', '--parents', '-n', '1', 'HEAD').toString().trim();
        if (parents !== [merge, base, head].join(' ')) {
            return run('The checkout does not match the event merge commit and both parents.');
        }
        // Compare the actual merged tree to its first parent. Treat renames as
        // deletion plus addition so a move cannot conceal a shared source.
        return classifyDiff(git('diff', '--raw', '--no-abbrev', '-z', '--no-renames',
            '--no-ext-diff', '--no-textconv', '--ignore-submodules=none', base, merge, '--'));
    } catch {
        return run('The event or complete merge diff could not be read.');
    }
}

if (require.main === module) {
    const {macos, reason} = decide();
    const output = 'macos=' + macos + '\n';
    if (process.env.GITHUB_OUTPUT) fs.appendFileSync(process.env.GITHUB_OUTPUT, output);
    else process.stdout.write(output);
    if (process.env.GITHUB_STEP_SUMMARY) {
        fs.appendFileSync(process.env.GITHUB_STEP_SUMMARY,
            '### macOS / Apple Silicon — ' + macos + '\n\n' + reason + '\n\n'
            + 'To request the full suite, add `ci:macos` before the next PR event. '
            + 'Re-running this workflow uses its original event.\n');
    }
}

module.exports = {classifyDiff, decide};
