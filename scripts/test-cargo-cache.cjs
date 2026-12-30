'use strict';

const assert = require('node:assert/strict');
const {execFileSync, spawnSync} = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const {test} = require('node:test');
const {cacheRoot, options, run, status} = require('./cargo-cache.cjs');

function fixture(t) {
    const base = fs.realpathSync(os.tmpdir());
    const dir = fs.mkdtempSync(path.join(base, 'cerune-cache-'));
    t.after(() => {
        const checked = fs.realpathSync(dir);
        assert.equal(path.dirname(checked), base);
        assert.match(path.basename(checked), /^cerune-cache-[A-Za-z0-9]{6}$/);
        fs.rmSync(checked, {recursive: true});
    });
    const root = path.join(dir, '.cerune-cargo-cache');
    const original = path.join(dir, 'target');
    fs.mkdirSync(original);
    fs.writeFileSync(path.join(original, 'keep'), 'existing build');
    function build(args = ['check'], callback = () => 0, cwd = dir, version = 'rustc 1') {
        return run(root, cwd, args, version, callback, {});
    }
    function create(args = ['check']) {
        let entry;
        assert.equal(build(args, (_, env) => {
            const target = env.CARGO_TARGET_DIR;
            assert.equal(env.CARGO_BUILD_BUILD_DIR, target);
            entry = path.dirname(target);
            assert.equal(path.dirname(entry), root);
            fs.writeFileSync(path.join(target, 'compiled'), 'artifact');
            return 0;
        }), 0);
        return entry;
    }
    return {dir, root, original, build, create};
}

function age(entry, days = 31) {
    const old = new Date(Date.now() - days * 86400000);
    fs.utimesSync(path.join(entry, 'last-use'), old, old);
}

test('status is read-only, and only a Cerune Git clone qualifies', t => {
    const {dir, root} = fixture(t);
    assert.deepEqual(status(root), {root, keepDays: 30, entries: []});
    assert(!fs.existsSync(root));
    const env = {...process.env};
    for (const name of ['GIT_DIR', 'GIT_COMMON_DIR', 'GIT_WORK_TREE']) delete env[name];
    execFileSync('git', ['init', '-q'], {cwd: dir, env});
    const manifest = path.join(dir, 'Cargo.toml');
    fs.writeFileSync(manifest, '[package]\nname = "other"\n');
    assert.throws(() => cacheRoot(dir), /Cerune repository/);
    fs.writeFileSync(manifest, '[package]\nname = "cerune-lang"\n');
    assert.throws(() => cacheRoot(dir), /Cerune repository/);
    fs.appendFileSync(manifest, 'repository = "https://github.com/Cerune-Lang/Cerune"\n');
    assert.equal(cacheRoot(dir), root);
    assert(!fs.existsSync(root));
});

test('reject path overrides and ambiguous targets before preparing a cache', () => {
    for (const args of [
        ['clean'], ['+nightly', 'build'], ['test', '--manifest-path', 'other/Cargo.toml'],
        ['test', '-mother'], ['check', '-vm', 'other'], ['check', '--target-dir=target'],
        ['check', '--config', 'file'], ['check', '-Zunstable-options'], ['build', '--artifact-dir', 'out'],
        ['build', '--target', '../other'], ['build', '--target', 'x-other.json'],
        ['build', '--target=a-b', '--target=c-d'], ['test', '--profile=../release'],
        ['check', '-r', '--profile', 'dev'], ['build', '--profile'],
    ]) assert.throws(() => options(args, {}));
    for (const name of ['CARGO_TARGET_DIR', 'CARGO_BUILD_TARGET_DIR', 'CARGO_BUILD_BUILD_DIR',
        'CARGO_BUILD_DIR', 'CARGO_BUILD_TARGET', 'RUSTC', 'cargo_target_dir']) {
        assert.throws(() => options(['build'], {[name]: 'other'}), /Unset/);
    }
    assert.deepEqual(options(['test', '--locked', '--test', 'examples', '--', '--profile'], {}),
        {profile: 'test', target: undefined});
});

test('reuse one target across trusted checkouts, refreshing local packages on switch', t => {
    const {dir, root, build, create} = fixture(t);
    const entry = create();
    const linked = path.join(dir, 'linked');
    const args = ['build', '--locked', '--features', 'tls'];
    const calls = [];
    const cargo = (argv, env) => {
        assert.equal(env.CARGO_TARGET_DIR, path.join(entry, 'target'));
        calls.push(argv);
        return 0;
    };
    assert.equal(build(args, cargo, linked), 0);
    assert.equal(build(args, cargo, linked), 0);
    assert.deepEqual(calls, [
        ['clean', '--frozen', '-p', 'cerune-lang', '-p', 'cerune-gpu', '--profile', 'dev'], args, args,
    ]);
    assert.equal(status(root).entries.length, 1);
    for (const other of [['build', '-r'], ['test'], ['check', '--target=wasm32-unknown-unknown']]) {
        assert.notEqual(create(other), entry);
    }
    build(['check'], () => 0, dir, 'rustc 2');
    assert.equal(status(root).entries.length, 5);
});

test('a failed refresh stops the build, preserves the checkout and releases the lock', t => {
    const {build, create, root} = fixture(t);
    create();
    assert.equal(build(['build'], ([cmd]) => {
        assert.equal(cmd, 'clean');
        return 101;
    }, 'another'), 101);
    assert.equal(build(['build'], ([cmd]) => {
        assert.equal(cmd, 'build');
        return 42;
    }), 42);
    assert.throws(() => build(['build'], () => { throw new Error('spawn'); }), /spawn/);
    assert.equal(status(root).entries[0].state, 'keep');
});

test('prune only expired, inactive outputs and leave existing target intact', t => {
    const {root, original, create, build} = fixture(t);
    const old = create(['build', '--release']);
    const recent = create(['build', '--profile', 'dist']);
    const current = create();
    age(old);
    age(recent, 29);
    age(current);
    assert.equal(status(root).entries.filter(e => e.state === 'would-prune').length, 2);
    assert(fs.existsSync(old));
    assert.equal(build(), 0);
    assert(!fs.existsSync(old));
    assert(fs.existsSync(recent));
    assert(fs.existsSync(path.join(current, 'target', 'compiled')));
    assert.equal(fs.readFileSync(path.join(original, 'keep'), 'utf8'), 'existing build');
    assert(status(root).entries.every(e => e.state === 'keep'));
});

test('concurrent wrappers skip busy outputs even when the last-use record is old', t => {
    const {root, create, build} = fixture(t);
    const busy = create();
    age(busy);
    build(['check'], () => {
        assert.equal(status(root).entries[0].state, 'busy');
        assert.throws(() => build(), /in use/);
        create(['test']);
        assert(fs.existsSync(path.join(busy, 'target', 'compiled')));
        return 0;
    });
    assert(status(root).entries.every(e => e.state === 'keep'));
});

test('unknown folders and malformed, copied or incomplete records survive collection', t => {
    const {root, create, build} = fixture(t);
    const bad = create();
    const copied = create(['test']);
    const extra = create(['build', '-r']);
    const unknown = path.join(root, 'v1-dev-00000000000000000000');
    fs.mkdirSync(unknown);
    fs.copyFileSync(path.join(bad, 'last-use'), path.join(copied, 'last-use'));
    fs.writeFileSync(path.join(bad, 'last-use'), '../target');
    fs.writeFileSync(path.join(extra, 'notes'), 'retain');
    for (const dir of [bad, copied, extra]) age(dir);
    assert.throws(() => build(), /Invalid last-use/);
    assert(status(root).entries.every(e => e.state === 'unrecognized'));
    create(['build', '--profile', 'dist']);
    for (const dir of [bad, copied, extra, unknown]) assert(fs.existsSync(dir));
});

test('refuse foreign cache roots, junctions and links inside expired targets', t => {
    const {root, original, create, build} = fixture(t);
    fs.symlinkSync(original, root, 'junction');
    assert.throws(() => build(), /regular cache directory/);
    fs.unlinkSync(root);
    fs.mkdirSync(root);
    assert.throws(() => build(), /Missing cache owner/);
    fs.rmdirSync(root);
    const entry = create();
    const link = path.join(entry, 'target', 'redirect');
    fs.symlinkSync(original, link, 'junction');
    age(entry);
    assert.throws(() => build(), /Unexpected link/);
    assert.equal(status(root).entries[0].state, 'unrecognized');
    create(['test']);
    assert(fs.lstatSync(link).isSymbolicLink());
    assert.equal(fs.readFileSync(path.join(original, 'keep'), 'utf8'), 'existing build');
});

test('a redirect at the output directory or a linked marker prevents reuse and pruning', t => {
    const {dir, root, original, build, create} = fixture(t);
    assert.throws(() => run(original, dir, ['build'], 'rustc', () => 0, {}), /Unexpected cache root/);
    const entry = create();
    const linked = create(['test']);
    const target = path.join(entry, 'target');
    fs.unlinkSync(path.join(target, 'compiled'));
    fs.rmdirSync(target);
    fs.symlinkSync(original, target, 'junction');
    fs.linkSync(path.join(linked, 'last-use'), path.join(dir, 'other-link'));
    age(entry);
    age(linked);
    assert.throws(() => build(), /Invalid cache contents/);
    assert.throws(() => build(['test']), /Invalid cache contents/);
    assert(status(root).entries.every(e => e.state === 'unrecognized'));
    create(['build', '-r']);
    assert(fs.lstatSync(target).isSymbolicLink());
    assert(fs.existsSync(path.join(linked, 'target', 'compiled')));
    assert.equal(fs.readFileSync(path.join(original, 'keep'), 'utf8'), 'existing build');
});

test('real Cargo checks older sources after switching to a linked worktree', t => {
    const {dir, original} = fixture(t);
    const main = path.join(dir, 'main');
    const linked = path.join(dir, 'linked');
    const env = {...process.env};
    for (const name of Object.keys(env)) {
        if (/^(GIT_|CARGO_|RUSTC)/i.test(name)) delete env[name];
    }
    env.GIT_CONFIG_NOSYSTEM = '1';
    env.GIT_CONFIG_GLOBAL = path.join(dir, 'empty.gitconfig');
    env.CARGO_NET_OFFLINE = 'true';
    env.CARGO_HOME = path.join(dir, 'cargo-home');
    fs.mkdirSync(env.CARGO_HOME);
    const normal = JSON.stringify(original);
    fs.writeFileSync(path.join(env.CARGO_HOME, 'config.toml'),
        '[build]\ntarget-dir = ' + normal + '\nbuild-dir = ' + normal + '\n');
    fs.mkdirSync(main);
    execFileSync('git', ['init', '-q', '-b', 'main'], {cwd: main, env});
    execFileSync('git', ['worktree', 'add', '-q', '--orphan', '-b', 'linked', linked], {cwd: main, env});

    for (const cwd of [main, linked]) {
        for (const name of ['scripts', 'src', 'gpu/src']) fs.mkdirSync(path.join(cwd, name), {recursive: true});
        fs.copyFileSync(require.resolve('./cargo-cache.cjs'), path.join(cwd, 'scripts/cargo-cache.cjs'));
        const version = 'version = "0.1.0"\nedition = "2021"\n';
        fs.writeFileSync(path.join(cwd, 'Cargo.toml'), '[package]\nname = "cerune-lang"\n' + version
            + 'repository = "https://github.com/Cerune-Lang/Cerune"\n[dependencies]\ncerune-gpu = { path = "gpu" }\n');
        fs.writeFileSync(path.join(cwd, 'gpu/Cargo.toml'), '[package]\nname = "cerune-gpu"\n' + version);
        fs.writeFileSync(path.join(cwd, 'gpu/src/lib.rs'), 'pub const LINKED: bool = ' + (cwd === linked) + ';\n');
        fs.writeFileSync(path.join(cwd, 'src/lib.rs'), cwd === main ? 'pub fn first() {}\n'
            : 'const _: () = assert!(!cerune_gpu::LINKED, "checked both linked sources");\n');
        // Both files predate the first build. Cargo can otherwise trust the other tree's timestamps.
        for (const file of ['src/lib.rs', 'gpu/src/lib.rs']) fs.utimesSync(path.join(cwd, file), 1e9, 1e9);
    }
    const check = (cwd, flag) => spawnSync(process.execPath, ['scripts/cargo-cache.cjs', 'check', flag],
        {cwd, env, encoding: 'utf8'});
    const first = check(main, '--offline');
    assert.equal(first.status, 0, first.stderr);
    fs.copyFileSync(path.join(main, 'Cargo.lock'), path.join(linked, 'Cargo.lock'));
    const second = check(linked, '--frozen');
    assert.equal(second.status, 101, second.stderr);
    assert.match(second.stderr, /checked both linked sources/);
    assert.equal(status(path.join(main, '.cerune-cargo-cache')).entries.length, 1);
    assert(!fs.existsSync(path.join(linked, '.cerune-cargo-cache')));
    assert.deepEqual(fs.readdirSync(original), ['keep']);
});
