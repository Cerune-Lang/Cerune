'use strict';

// Only opt in from trusted worktrees. Cargo runs build scripts from the checkout.
const assert = require('node:assert/strict');
const {execFileSync, spawnSync} = require('node:child_process');
const {createHash, randomBytes} = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');

const usage = 'Usage: node scripts/cargo-cache.cjs status | build|check|test|clippy [Cargo options]';
const keepDays = 30;
const keyPattern = /^v1-(dev|test|release|bench|dist)-[0-9a-f]{20}$/;
const hash = value => createHash('sha256').update(JSON.stringify(value)).digest('hex').slice(0, 20);
const stat = file => fs.lstatSync(file, {throwIfNoEntry: false});

function cacheRoot(cwd) {
    for (const name of ['GIT_DIR', 'GIT_COMMON_DIR', 'GIT_WORK_TREE']) {
        assert(!process.env[name], 'Unset ' + name + ' before using the cache');
    }
    const [common, top, extra] = execFileSync('git',
        ['rev-parse', '--path-format=absolute', '--git-common-dir', '--show-toplevel'],
        {cwd, encoding: 'utf8'}).trimEnd().split(/\r?\n/);
    assert(!extra && path.isAbsolute(common) && path.basename(common) === '.git'
        && stat(common)?.isDirectory() && path.relative(top, cwd) === '',
        'Expected a regular Git clone or its linked worktree');
    const main = fs.realpathSync(path.dirname(common));
    for (const dir of new Set([main, cwd])) {
        const manifest = path.join(dir, 'Cargo.toml');
        const text = stat(manifest)?.isFile() && fs.readFileSync(manifest, 'utf8');
        assert(text && /^\[package\]\s+name\s*=\s*"cerune-lang"\s*$/m.test(text)
            && /^repository\s*=\s*"https:\/\/github\.com\/Cerune-Lang\/Cerune"\s*$/m.test(text),
            'Expected the Cerune repository');
    }
    return path.join(main, '.cerune-cargo-cache');
}

function options([command, ...args], env = process.env) {
    assert(['build', 'check', 'test', 'clippy'].includes(command), usage);
    for (const name of Object.keys(env)) {
        assert(!/^(?:CARGO_(?:TARGET_DIR|BUILD_DIR|ARTIFACT_DIR|BUILD_(?:TARGET|TARGET_DIR|BUILD_DIR|ARTIFACT_DIR|RUSTC))|RUSTC)$/i.test(name),
            'Unset ' + name + ' before using the cache');
    }
    let profile, target;
    for (let i = 0; i < args.length && args[i] !== '--'; ++i) {
        const arg = args[i];
        if (/^--target(?:=|$)/.test(arg)) {
            const value = arg === '--target' ? args[++i] : arg.slice(9);
            assert(!target && value && /^[a-zA-Z0-9_]+(?:-[a-zA-Z0-9_.]+)+$/.test(value)
                && !value.endsWith('.json'), 'Expected a single target triple');
            target = value;
        } else if (arg === '-r' || arg === '--release' || /^--profile(?:=|$)/.test(arg)) {
            const value = arg === '--profile' ? args[++i] : arg.startsWith('--profile=') ? arg.slice(10) : 'release';
            assert(!profile && /^(dev|test|release|bench|dist)$/.test(value), 'Expected one Cerune profile');
            profile = value;
        } else if (arg.startsWith('-')) {
            // A short option group could hide -m (manifest) or -Z (unstable overrides).
            assert(!/^--(?:config|manifest-path|target-dir|build-dir|artifact-dir|out-dir|lockfile-path)(?:=|$)/.test(arg)
                && (arg.startsWith('--') || /^-(?:v+|q|j\d*|p|F)$/.test(arg)), 'Unsupported option ' + arg);
        }
    }
    return {profile: profile || (command === 'test' ? 'test' : 'dev'), target};
}

function ownerOf(root, create) {
    assert(path.isAbsolute(root) && path.basename(root) === '.cerune-cargo-cache', 'Unexpected cache root');
    const file = path.join(root, 'owner');
    if (!stat(root)) {
        if (!create) return;
        fs.mkdirSync(root, {mode: 0o700});
        fs.writeFileSync(file, randomBytes(16).toString('hex'), {flag: 'wx'});
    }
    assert(stat(root).isDirectory(), 'Expected a regular cache directory');
    const info = stat(file);
    assert(info?.isFile() && info.nlink === 1 && info.size === 32, 'Missing cache owner');
    const owner = fs.readFileSync(file, 'utf8');
    assert(/^[0-9a-f]{32}$/.test(owner), 'Invalid cache owner');
    return owner;
}

// Reject links (including Windows junctions) before Cargo or pruning can follow them.
function checkTree(dir) {
    for (const item of fs.readdirSync(dir, {withFileTypes: true})) {
        if (item.isDirectory()) checkTree(path.join(dir, item.name));
        else assert(item.isFile(), 'Unexpected link or special file in ' + dir);
    }
}

function inspect(dir, owner) {
    const key = path.basename(dir);
    const file = path.join(dir, 'last-use');
    const target = path.join(dir, 'target');
    assert(keyPattern.test(key) && stat(dir)?.isDirectory(), 'Invalid cache directory');
    assert.deepEqual(fs.readdirSync(dir).sort(), ['last-use', 'target'], 'Unexpected cache contents');
    const info = stat(file);
    assert(stat(target)?.isDirectory() && info?.isFile() && info.nlink === 1 && info.size < 128,
        'Invalid cache contents');
    assert(path.relative(target, fs.realpathSync(target)) === '', 'Redirected cache target');
    const [id, name, checkout, extra] = fs.readFileSync(file, 'utf8').split(' ');
    assert(id === owner && name === key && /^[0-9a-f]{20}$/.test(checkout)
        && extra === undefined, 'Invalid last-use record');
    return {checkout, lastUsed: info.mtime, target};
}

function locked(dir, action) {
    // A crashed wrapper may leave a lock. Age alone cannot prove that Cargo exited.
    const lock = dir + '.lock';
    fs.mkdirSync(lock);
    try {
        return action();
    } finally {
        fs.rmdirSync(lock);
    }
}

function scan(root, owner, active) {
    const entries = [];
    for (const key of fs.readdirSync(root).sort()) {
        if (key === active || key === 'owner' || key.endsWith('.lock')) continue;
        const dir = path.join(root, key);
        const entry = {key, state: 'unrecognized'};
        entries.push(entry);
        if (!keyPattern.test(key)) continue;
        const expired = () => {
            const {target, lastUsed} = inspect(dir, owner);
            entry.lastUsed = lastUsed;
            if (Date.now() - lastUsed >= keepDays * 86400000) return target;
            entry.state = 'keep';
        };
        try {
            if (stat(dir + '.lock')) {
                entry.state = 'busy';
                continue;
            }
            const candidate = expired();
            if (!candidate) continue;
            if (!active) {
                checkTree(candidate);
                entry.state = 'would-prune';
                continue;
            }
            // Another build may have refreshed the candidate since the first inspection.
            locked(dir, () => {
                const target = expired();
                if (!target) return;
                checkTree(target);
                fs.rmSync(target, {recursive: true});
                fs.unlinkSync(path.join(dir, 'last-use'));
                fs.rmdirSync(dir);
                entry.state = 'pruned';
            });
        } catch (error) {
            entry.reason = error.message;
        }
    }
    return entries;
}

function status(root) {
    const owner = ownerOf(root, false);
    return {root, keepDays, entries: owner ? scan(root, owner) : []};
}

function run(root, cwd, args, toolchain, cargo, env = process.env) {
    const {profile, target} = options(args, env);
    const key = 'v1-' + profile + '-' + hash([toolchain, target]);
    const checkout = hash(cwd);
    const owner = ownerOf(root, true);
    const dir = path.join(root, key);
    const output = path.join(dir, 'target');
    const marker = path.join(dir, 'last-use');
    const childEnv = {...env, CARGO_TARGET_DIR: output, CARGO_BUILD_BUILD_DIR: output};
    assert(!stat(dir + '.lock'), 'Cache in use. Check ' + dir + '.lock');
    return locked(dir, () => {
        if (!stat(dir)) {
            fs.mkdirSync(dir);
            fs.mkdirSync(output);
            fs.writeFileSync(marker, [owner, key, checkout].join(' '), {flag: 'wx'});
        }
        const previous = inspect(dir, owner);
        checkTree(output);
        for (const entry of scan(root, owner, key)) {
            if (entry.state === 'pruned') console.error('Pruned ' + entry.key);
            if (entry.reason) console.error('Skipped ' + entry.key + '. ' + entry.reason);
        }

        // An older source file in the other checkout can look fresh to Cargo.
        // Rebuild the two local packages but keep registry and Git dependencies.
        if (previous.checkout !== checkout) {
            const clean = ['clean', '--frozen', '-p', 'cerune-lang', '-p', 'cerune-gpu', '--profile', profile];
            if (target) clean.push('--target', target);
            const result = cargo(clean, childEnv);
            if (result !== 0) return result;
            fs.writeFileSync(marker, [owner, key, checkout].join(' '));
        }
        try {
            return cargo(args, childEnv);
        } finally {
            const now = new Date();
            fs.lutimesSync(marker, now, now);
        }
    });
}

function main(args) {
    const flags = args.includes('--') ? args.slice(0, args.indexOf('--')) : args;
    if (!args.length || flags.includes('--help') || flags.includes('-h')) {
        console.log(usage);
        return 0;
    }
    const cwd = fs.realpathSync(path.resolve(__dirname, '..'));
    const root = cacheRoot(cwd);
    if (args[0] === 'status') {
        assert(args.length === 1, usage);
        console.log(JSON.stringify(status(root), null, 2));
        return 0;
    }
    const toolchain = ['rustc', 'cargo'].map(bin => execFileSync(bin, ['-vV'], {cwd, encoding: 'utf8'}));
    return run(root, cwd, args, toolchain, (argv, env) => {
        const result = spawnSync('cargo', argv, {cwd, env, stdio: 'inherit'});
        if (result.error) throw result.error;
        return result.status ?? 1;
    });
}

if (require.main === module) {
    try {
        process.exitCode = main(process.argv.slice(2));
    } catch (error) {
        console.error(error.message);
        process.exitCode = 1;
    }
}

module.exports = {cacheRoot, options, run, status};
