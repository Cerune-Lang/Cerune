'use strict';
// Combine only archives already exercised on this runner. No tools are fetched here.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {createHash} = require('node:crypto');
const {execFileSync, spawnSync} = require('node:child_process');
const {archiveTool} = require('./archive-tool.cjs');
const [target, temp] = process.argv.slice(2);
const base = path.resolve(temp);
const work = path.join(base, 'kit-smoke');
const output = path.join(base, 'kit-archives');
const stage = path.join(work, 'cerune-kit');
const windows = process.platform === 'win32';
const suffix = windows ? '.exe' : '';
const compiler = 'cerune' + suffix;
const runtime = ['x86_64-unknown-linux-gnu', 'x86_64-pc-windows-msvc'].includes(target);
const sha = file => createHash('sha256').update(fs.readFileSync(file)).digest('hex');
const run = (cmd, args) => execFileSync(cmd, args, {encoding:'utf8', timeout: 120000}).trim();
const tar = archiveTool();
function extract(file, dest) {
    const checksum = fs.readFileSync(file + '.sha256', 'utf8').trim().split(/\s+/);
    assert.deepEqual(checksum, [sha(file), path.basename(file)]);
    fs.mkdirSync(dest);
    run(tar, ['-xf', file, '-C', dest]);
}

fs.mkdirSync(work);
fs.mkdirSync(output);
const unpacked = path.join(base, 'compiler-archive-smoke', 'unpacked');
const binaries = fs.readdirSync(unpacked, {recursive:true}).filter(f => path.basename(f) === compiler);
assert.equal(binaries.length, 1);
fs.cpSync(path.dirname(path.join(unpacked, binaries[0])), stage, {recursive:true});
const version = run(path.join(stage, compiler), ['--version']).replace(/^cerune /, '');
assert.match(version, /^\d+\.\d+\.\d+(-[a-zA-Z0-9.-]+)?$/);
extract(path.join(base, 'gui-archives', 'cerune-gui-' + target + (windows ? '.zip' : '.tar.gz')), path.join(stage, 'gui'));
if (runtime) {
    extract(path.join(base, 'runtime-input', 'cerune-process-runtime-' + version + '-' + target + '.tar.gz'), path.join(stage, 'process-runtime'));
    const metadata = JSON.parse(fs.readFileSync(path.join(stage, 'process-runtime', 'manifest.json')));
    assert.equal(metadata.target, target);
    assert.equal(metadata.version, version);
    assert.equal(metadata.source.commit, process.env.GITHUB_SHA);
}
const files = {};
for (const name of fs.readdirSync(stage, {recursive:true}).sort()) {
    const p = path.join(stage, name);
    const meta = fs.lstatSync(p);
    if (meta.isDirectory()) continue;
    assert(meta.isFile());
    files[name.split(path.sep).join('/')] = sha(p);
}
const record = {schema:'cerune-kit-v1', version, target, files};
const manifest = 'cerune-kit.json';
fs.writeFileSync(path.join(stage, manifest), JSON.stringify(record, null, 2) + '\n', {flag:'wx'});
const name = 'cerune-kit-' + version + '-' + target + '.tar.gz';
const archive = path.join(output, name);
run(tar, ['-czf', archive, '-C', work, 'cerune-kit']);
fs.writeFileSync(archive + '.sha256', sha(archive) + '  ' + name + '\n');

const unpack = path.join(work, 'unpacked');
extract(archive, unpack);
const source = path.join(unpack, 'cerune-kit');
const setup = path.join(source, compiler);
const full = path.join(work, 'full install');
const minimal = path.join(work, 'minimal');
const reject = (exe, args) => {
    const result = spawnSync(exe, args, {encoding:'utf8', timeout: 30000});
    assert.equal(result.status, 1, result.stderr);
    assert.match(result.stderr, /cerune: (doctor|install):/);
};
run(setup, ['install', full]);
const installed = path.join(full, compiler);
assert.deepEqual(JSON.parse(fs.readFileSync(path.join(full, manifest))), record);
const report = run(installed, ['doctor']);
assert(report.includes('compute-gpu: true'));
const cells = path.join(__dirname, '..', 'examples', 'compute', 'cells.ceru');
const cellsInput = path.join(path.dirname(cells), 'exposure.json');
assert.deepEqual(JSON.parse(run(installed,['compute',cells,'--function','exposure','--input',cellsInput,'--workers','2','--ssa','--pass','ssa-const-fold-v1'])),[19,-59,2147483647]);
assert(run(installed,['emit-wgsl',cells,'--function','exposure']).includes('@workgroup_size(64)'));
assert(report.includes('gui: installed') && report.includes('sqlite: true'));
assert(report.includes('process-runtime: ' + (runtime ? 'installed' : 'not installed')));
reject(setup, ['install', full]);
reject(setup, ['install', minimal, '--without-gui', '--without-gui']);
run(setup, ['install', minimal, '--without-gui', '--without-process-runtime']);
assert(!fs.existsSync(path.join(minimal, 'gui')) && !fs.existsSync(path.join(minimal, 'process-runtime')));
assert(run(path.join(minimal, compiler), ['doctor']).includes('gui: not installed'));
// Each route receives its own loopback peer. The fixture verifies both directions.
const network = path.join(__dirname, '..', 'examples', 'network');
const dialog = run(installed, ['project', 'test', '--manifest', path.join(network, 'Cerune.toml'),
    '--tests', path.join(network, 'Cerune.test.toml'), '--allow-read', network]);
const rows = dialog.split(/\r?\n/);
for (const [test, entry] of [['dialog','echo.ceru'],['background','async_echo.ceru']]) {
    for (const route of ['hir', 'mir', 'ssa', 'vm']) {
        assert(rows.includes(['PASS', test, entry, route].join('\t')), dialog);
    }
}
console.log('TCP: sync and asynchronous replies matched on HIR, MIR, SSA and VM');

const gallery = path.join(full, 'gui', 'gallery');
const font = process.platform === 'darwin' ? '/System/Library/Fonts/Supplemental/Arial.ttf' :
    '/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf';
const frames = path.join(work, 'frames');
run(path.join(full, 'gui', 'cerune-gui' + suffix), [
    ...(windows ? [] : ['--font', font]), '--size', '680x620', '--replay', path.join(gallery, 'studio.txt'),
    '--settings', path.join(work, 'settings.json'), '--out', frames, '--program', installed,
    '--', 'run', path.join(gallery, 'studio.ceru')
]);
assert.notEqual(sha(path.join(frames, 'studio.png')), sha(path.join(frames, 'night.png')));

// Exercise the installed compiler, gallery imports and offscreen renderer together.
const pulse = path.join(gallery, 'pulse.ceru');
const binary = {windowsHide:true, timeout:120000, maxBuffer:8 * 1024 * 1024};
const commands = execFileSync(installed, ['run-ir', pulse], binary);
assert(commands.equals(execFileSync(installed, ['run-vm', pulse], binary)), 'Pulse commands differ');
const host = path.join(full, 'gui', 'cerune-gui' + suffix);
const film = ['--film', '160x90', '--smooth', ...(windows ? [] : ['--font', font])];
const render = (input, ...flags) => spawnSync(host, [...film, ...flags], {...binary, input});
const quiet = render(commands);
assert.equal(quiet.status, 0, quiet.error?.message ?? quiet.stderr.toString());
assert.equal(quiet.stderr.length, 0);
const frameBytes = 160 * 90 * 3;
assert.equal(quiet.stdout.length, 96 * frameBytes);
assert(!quiet.stdout.subarray(0, frameBytes).equals(quiet.stdout.subarray(23*frameBytes, 24*frameBytes)));
const observed = render(commands, '--observe');
assert.equal(observed.status, 0, observed.error?.message ?? observed.stderr.toString());
assert(quiet.stdout.equals(observed.stdout), 'observation changed Pulse pixels');
const trace = observed.stderr.toString().trimEnd().split(/\r?\n/);
assert.equal(trace.length, 96);
trace.forEach((line, i) => assert.equal(line, `frame ${i} commands 388 pixels 14400`));
const partial = render(commands.subarray(0, -1));
assert.notEqual(partial.status, 0);
assert.match(partial.stderr.toString(), /frame 95: incomplete payload or line feed/);
assert(partial.stdout.equals(quiet.stdout.subarray(0, 95 * frameBytes)));
console.log('Pulse: 96 frames, truncated input kept 95. RGB SHA-256',
    createHash('sha256').update(quiet.stdout).digest('hex'));

fs.appendFileSync(path.join(source, 'gui', 'gallery', 'studio.ceru'), '!');
reject(setup, ['doctor']);
const invalid = path.join(work, 'invalid');
reject(setup, ['install', invalid]);
assert(!fs.existsSync(invalid));
console.log(report, name, sha(archive));
