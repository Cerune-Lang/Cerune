'use strict';
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
const {createHash} = require('node:crypto');
const {spawnSync} = require('node:child_process');
const {archiveTool} = require('./archive-tool.cjs');
const {testPackagedFfi} = require('./ffi-archive-smoke.cjs');
const {testProjectDistributions} = require('./project-distribution-smoke.cjs');
const hosts = {
    'x86_64-pc-windows-msvc': ['win32', 'x64', 'windows-2022'],
    'x86_64-unknown-linux-gnu': ['linux', 'x64', 'ubuntu-22.04'],
    'aarch64-unknown-linux-gnu': ['linux', 'arm64', 'ubuntu-22.04-arm'],
    'aarch64-apple-darwin': ['darwin', 'arm64', 'macos-26'],
};
function filename(value) {
    assert(typeof value === 'string' && /^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(value), 'expected a plain artifact filename');
    return value;
}
function selectArchive(plan, target) {
    assert(Object.hasOwn(hosts, target), `unsupported compiler target: ${target}`);
    const releases = plan.releases.filter(r => r.app_name === 'cerune-lang');
    assert.equal(releases.length, 1, 'exactly one Cerune release required');
    const release = releases[0];
    assert.match(release.app_version, /^\d+\.\d+\.\d+(?:[-+][A-Za-z0-9.-]+)?$/);
    const selected = release.artifacts.map(id => ({id, ...plan.artifacts[id]})).filter(a =>
        a.kind === 'executable-zip' && a.target_triples?.includes(target) &&
        a.assets?.some(asset => asset.kind === 'executable' && asset.name === 'cerune'));
    assert.equal(selected.length, 1, `exactly one compiler archive required for ${target}`);
    const archive = selected[0];
    assert.equal(archive.name, archive.id);
    assert.deepEqual(archive.target_triples, [target]);
    const binary = archive.assets.filter(a => a.kind === 'executable' && a.name === 'cerune');
    assert.equal(binary.length, 1);
    assert.equal(binary[0].path, hosts[target][0] === 'win32' ? 'cerune.exe' : 'cerune');
    filename(archive.name);
    filename(archive.checksum);
    assert.equal(plan.artifacts[archive.checksum]?.kind, 'checksum', 'checksum must be planned');
    return {archive: archive.name, checksum: archive.checksum, binary: binary[0].path, version: release.app_version};
}
function validatePlan(plan) {
    assert.equal(plan.ci.github.pr_run_mode, 'upload', 'PRs must build actual archives');
    const matrix = plan.ci.github.artifacts_matrix.include;
    assert.equal(matrix.length, Object.keys(hosts).length, 'all supported native hosts must be scheduled');
    assert.deepEqual(matrix.map(m => m.host).sort(), Object.keys(hosts).sort());
    for (const entry of matrix) {
        assert.deepEqual(entry.targets, [entry.host], 'cross-compiled output needs its own native execution runner');
        assert.equal(entry.runner, hosts[entry.host][2], `runner for ${entry.host}`);
        assert(!entry.container, 'container execution requires a separately verified host mapping');
        selectArchive(plan, entry.host);
    }
}
function files(dir) {
    return fs.readdirSync(dir).flatMap(name => {
        const file = path.join(dir, name), stat = fs.lstatSync(file);
        if (stat.isDirectory()) return files(file);
        assert(stat.isFile(), `extracted non-regular file: ${file}`);
        return [file];
    });
}
// Created by v0.12.0. A new writer and reader can agree with each other
// even if neither can replay an application saved before the upgrade.
function replayReleasedImages(run, exe, env, out) {
    const fixtures = path.join(__dirname, '../tests/fixtures/images');
    const expected = fs.readFileSync(path.join(fixtures, 'hours.jsonl'));
    for (const [route, name] of [['ir', 'hours.ir26.json'], ['vm', 'hours.vm21.json']]) {
        const trace = name + '.jsonl';
        fs.copyFileSync(path.join(fixtures, name), path.join(out, name));
        const result = run(exe, ['run-image', route, name, '--diagnostic-format', 'runtime-v1',
            '--trace', trace], env, out, 1);
        assert.equal(result.stdout, '朝\0\r\n\n8\n9\n', name + ' prior output');
        assert.equal(result.stderr, 'cerune: runtime-v1 code=array-index-out-of-bounds node=4 bytes=84..97\n',
            name + ' stop reason and source location');
        assert.deepEqual(fs.readFileSync(path.join(out, trace)), expected, name + ' event sequence');
    }
}
function testPackagedExamples(run, exe, env, out) {
    const copy = name => fs.cpSync(path.join(__dirname, '../examples', name), path.join(out, name), {recursive: true});
    const cli = (args, cwd = out) => {
        const r = run(exe, args, env, cwd);
        assert.equal(r.stderr, '', args.join(' ') + ' diagnostics');
        return r.stdout;
    };
    copy('packet_fields.ceru');
    for (const route of [['run'], ['run-mir'], ['run-mir', '--ssa'], ['run-vm']]) {
        const [cmd, ...flags] = route;
        assert.equal(cli([cmd, 'packet_fields.ceru', ...flags]), '港\ninvalid name length\nshort header\n', route.join(' '));
    }

    // Replay the saved instructions away from the source, including NUL and CR/LF.
    const source = 'packet_counter.ceru';
    copy(source);
    for (const kind of ['ir', 'vm']) {
        cli(['build', kind, source, '--include-sources', '-o', 'packet.' + kind + '.json']);
    }
    fs.renameSync(path.join(out, source), path.join(out, source + '.saved'));
    for (const kind of ['ir', 'vm']) {
        assert.equal(cli(['run-image', kind, 'packet.' + kind + '.json']),
            'packet counter\n9223372036854775808\n9223372036854775809\n1\n3\ntrue\n9\ntrue\n受信\0\r\n\n', kind + ' replay');
    }

    copy('project_limits');
    const {tests} = JSON.parse(cli(['project', 'test', '--manifest', 'Cerune.toml', '--tests',
        'Cerune.test.toml', '--allow-read', '.', '--json'], path.join(out, 'project_limits')));
    for (const name of ['exact', 'short-array', 'short-string']) {
        assert.equal(tests[name].passed, true, name);
        assert.deepEqual(tests[name].runs.map(r => r.route),
            ['hir', 'mir', 'ssa', 'ssa-const-fold-v1', 'ssa-copy-elim-v1', 'ssa-sccp-v1', 'ssa-licm-v1', 'vm'], name);
    }
}
function testPackagedSqlite(run, exe, env, out) {
    const project = path.join(out, 'sqlite-example');
    fs.cpSync(path.join(__dirname, '../examples/sqlite'), project, {recursive: true});
    const cli = args => {
        const r = run(exe, args, env, project);
        assert.equal(r.stderr, '', 'packaged SQLite diagnostics');
        return r.stdout;
    };
    const rights = {read: true, write: false, ddl: false};
    const plan = JSON.parse(cli(['project', 'plan', 'table-count', '--manifest', 'Cerune.toml', '--json']));
    assert.deepEqual(plan.run_permissions.database, rights);
    const digest = createHash('sha256').update(fs.readFileSync(path.join(project, 'Cerune.permissions.toml'))).digest('hex');
    assert.equal(plan.run_permissions.sha256, digest);

    const graph = JSON.parse(cli(['project', 'graph', 'packet-store', '--manifest', 'Cerune.locked.toml',
        '--allow-read', '.', '--json']));
    assert.equal(graph.packages['packages/packet-format'].version, '1.0.0');
    const lock = createHash('sha256').update(fs.readFileSync(path.join(project, 'Cerune.lock'))).digest('hex');
    assert.equal(graph.sources.dependency_lock_sha256, lock);
    const suite = JSON.parse(cli(['project', 'test', '--manifest', 'Cerune.locked.toml',
        '--tests', 'Cerune.test.toml', '--allow-read', '.', '--case', 'store-packet', '--json']));
    const packet = suite.tests['store-packet'];
    assert.equal(packet.passed, true);
    assert.equal(packet.permissions_sha256, digest);
    assert.deepEqual(packet.runs.map(r => r.route), ['hir', 'mir', 'ssa', 'vm']);
    for (const {result} of packet.runs) {
        assert.equal(result.source_sha256, graph.sources.source_sha256);
        assert.equal(result.dependency_lock_sha256, lock);
        assert.match(result.sqlite_rows_sha256, /^[0-9a-f]{64}$/);
        assert.equal(result.sqlite_rows_sha256, packet.runs[0].result.sqlite_rows_sha256);
    }

    // Each interpreter reads its own empty database with the packaged SQLite library.
    for (const route of ['hir', 'mir', 'ssa', 'vm']) {
        const db = path.join(fs.realpathSync(project), route + '.sqlite');
        fs.writeFileSync(db, '', {flag: 'wx'});
        const config = route + '.json';
        fs.writeFileSync(path.join(project, config), JSON.stringify({
            schema: 'cerune-sqlite-config-v1', path: db, permissions: rights,
            limits: {statements: 4, sql_bytes: 1024, parameters: 8, parameter_bytes: 1024,
                rows: 16, cells: 16, result_bytes: 1024, work_units: 100},
        }));
        assert.equal(cli(['project', 'run', 'table-count', '--manifest', 'Cerune.toml', '--allow-read', '.',
            '--route', route, '--permissions-sha256', digest, '--db-config', config]), '0\n', route + ' table count');
        if (route === 'hir') {
            assert.equal(cli(['run', 'query.ceru', '--db-config', config]), 'NULL\n-7\n1.5\n6\n[0, 255]\n', 'five SQLite values');
        }
    }
}
// Inspect version requirements before attempting to load the executable.
// A successful launch is still required on the matching architecture.
function glibcReport(versions, host) {
    const section = versions.split(/^Version needs section /m)[1]?.split(/\r?\n\r?\n/)[0];
    assert(section, 'readelf did not report a version needs section');
    const names = Array.from(section.matchAll(/\bName:\s+(GLIBC_\S+)/g), m => m[1]);
    const required = [...new Set(names)].sort((a, b) => a.localeCompare(b, 'en', {numeric: true}));
    const numeric = required.filter(name => /^GLIBC_\d+(?:\.\d+)+$/.test(name));
    assert(numeric.length, 'no numeric glibc requirements found');
    assert.match(host.trim(), /^glibc \d+(?:\.\d+)+$/);
    return {host: host.trim(), required, highest_numeric: numeric.at(-1)};
}
function smoke(plan, target, inputDir, outputDir) {
    assert.deepEqual(hosts[target]?.slice(0, 2), [process.platform, process.arch], 'target must match the executing OS and CPU');
    const selected = selectArchive(plan, target);
    const out = path.resolve(outputDir), input = path.resolve(inputDir);
    fs.mkdirSync(out);
    const observation = {schema: 'cerune-compiler-archive-smoke-v1', target, version: selected.version, commit: process.env.GITHUB_SHA, archive: selected.archive, commands: [], success: false};
    const save = () => fs.writeFileSync(path.join(out, 'observations.json'), JSON.stringify(observation, null, 2) + '\n');
    function run(exe, args, env, cwd = out, expectedStatus = 0) {
        const r = spawnSync(exe, args, {cwd, env, encoding: 'utf8', timeout: 60000, maxBuffer: 4 * 1024 * 1024});
        observation.commands.push({exe, args, cwd, expectedStatus, status: r.status, signal: r.signal, stdout: r.stdout, stderr: r.stderr, error: r.error?.message});
        save();
        assert(!r.error && r.status === expectedStatus,
            `${exe} expected status ${expectedStatus}, got ${r.status}: ${r.error?.message || r.stderr}`);
        return r;
    }
    try {
        const archive = path.join(input, selected.archive), checksum = path.join(input, selected.checksum);
        assert(fs.lstatSync(archive).isFile(), 'missing or linked compiler archive');
        assert(fs.lstatSync(checksum).isFile(), 'missing or linked checksum');
        const sha256 = createHash('sha256').update(fs.readFileSync(archive)).digest('hex');
        const checksumText = fs.readFileSync(checksum, 'utf8').trimEnd();
        assert([`${sha256} *${selected.archive}`, `${sha256}  ${selected.archive}`].includes(checksumText), 'archive checksum mismatch');
        observation.sha256 = sha256;
        const unpacked = path.join(out, 'unpacked');
        fs.mkdirSync(unpacked);
        const entries = run(archiveTool(), ['-tf', archive]).stdout.trim().split(/\r?\n/);
        for (const entry of entries) {
            assert(entry && !entry.startsWith('/') && !entry.includes('\\') && !entry.includes(':') &&
                !entry.split('/').includes('..'), `unsafe archive entry: ${entry}`);
        }
        run(archiveTool(), ['-xf', archive, '-C', unpacked]);
        const contents = files(unpacked);
        const notices = contents.filter(f => path.basename(f) === 'LICENSE-FFI');
        assert.equal(notices.length, 1, 'exactly one FFI license file required');
        const notice = file => fs.readFileSync(file, 'utf8').replace(/\r\n/g, '\n');
        assert.equal(notice(notices[0]), notice(path.join(__dirname, '../LICENSE-FFI')), 'FFI notice differs from source');
        const binaries = contents.filter(f => path.basename(f) === selected.binary);
        assert.equal(binaries.length, 1, 'exactly one extracted compiler required');
        const exe = binaries[0], env = {...process.env, PATH: ''};
        if (process.platform === 'linux') {
            const tools = {...process.env, LC_ALL: 'C'};
            const versions = run('readelf', ['--version-info', '--wide', exe], tools);
            const host = run('getconf', ['GNU_LIBC_VERSION'], tools);
            observation.glibc = glibcReport(versions.stdout, host.stdout);
            save();
        }
        const version = run(exe, ['--version'], env);
        assert.equal(version.stdout, `cerune ${selected.version}\n`, 'packaged compiler version');
        assert.equal(version.stderr, '', 'version diagnostics');
        const help = run(exe, ['--help'], env);
        assert(help.stdout.includes(`Cerune ${selected.version}`), 'packaged compiler version/help mismatch');
        fs.writeFileSync(path.join(out, 'minimal.ceru'), 'print(7);\n');
        const execution = run(exe, ['run', path.join(out, 'minimal.ceru')], env);
        assert.equal(execution.stdout, '7\n', 'minimal source output');
        assert.equal(execution.stderr, '', 'minimal source diagnostics');
        testPackagedExamples(run, exe, env, out);
        replayReleasedImages(run, exe, env, out);
        const projectDir = path.join(out, 'counter');
        run(exe, ['project', 'init', 'counter'], env);
        const suite = run(exe, ['project', 'test', '--manifest', 'Cerune.toml', '--tests', 'Cerune.test.toml', '--allow-read', '.', '--json'], env, projectDir);
        const cases = JSON.parse(suite.stdout).tests;
        assert.deepEqual(Object.keys(cases).sort(), ['count-unit', 'next-negative', 'next-overflow']);
        for (const result of Object.values(cases)) assert.equal(result.passed, true);
        assert.equal(suite.stderr, '', 'project test diagnostics');
        const planResult = run(exe, ['project', 'plan', 'count', '--manifest', 'Cerune.toml'], env, projectDir);
        assert.equal(planResult.stdout, [
            'target\tcount', 'entry\tsrc/main.ceru', 'route\thir', 'allow-read\t.',
            'source-root\tsrc', 'source-root\ttests', '',
        ].join('\n'), 'packaged project plan');
        assert.equal(planResult.stderr, '', 'project plan diagnostics');
        const count = run(exe, ['project', 'run', 'count', '--manifest', 'Cerune.toml', '--allow-read', '.', '--', '-2'], env, projectDir);
        assert.equal(count.stdout, '-1\n', 'packaged counter output');
        assert.equal(count.stderr, '', 'counter diagnostics');
        if (target === 'x86_64-pc-windows-msvc' || target === 'x86_64-unknown-linux-gnu') {
            testProjectDistributions(run, exe, target, process.env.CERUNE_SMOKE_CLANG, out, env);
        }
        testPackagedSqlite(run, exe, env, out);
        observation.ffi = testPackagedFfi(run, exe, env, out);
        observation.success = true;
        save();
        return observation;
    } catch (error) {
        observation.error = error.message;
        save();
        throw error;
    }
}
if (require.main === module) {
    try {
        const [planFile, target, input, output, ...extra] = process.argv.slice(2);
        assert(planFile && target && !extra.length, 'usage: node compiler-archive-smoke.cjs <plan.json> <validate-plan|target> [artifacts new-output]');
        const plan = JSON.parse(fs.readFileSync(planFile, 'utf8'));
        if (target === 'validate-plan') { assert(!input && !output); validatePlan(plan); console.log(Object.keys(hosts).length, 'native compiler archive targets planned'); }
        else { assert(input && output); const r = smoke(plan, target, input, output); console.log(`${r.target}: packaged compiler, UTF-8, saved images, project limits and commands, SQLite and FFI examples passed`); }
    } catch (error) { console.error(error.message); process.exitCode = 1; }
}
module.exports = {selectArchive, validatePlan, smoke, hosts, glibcReport};
