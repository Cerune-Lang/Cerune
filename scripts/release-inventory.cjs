'use strict';
// Check exactly the files that dist's announce job selects from this run.
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
const {createHash} = require('node:crypto');

const targets = ['aarch64-apple-darwin',
    'aarch64-unknown-linux-gnu', 'x86_64-unknown-linux-gnu', 'x86_64-pc-windows-msvc'];
function inventory(version) {
    const compilers = ['source.tar.gz'];
    const archives = [];
    const runtimes = [];
    for (const target of targets) {
        const win = target.endsWith('windows-msvc');
        compilers.push('cerune-lang-' + target + (win ? '.zip' : '.tar.xz'));
        archives.push('cerune-gui-' + target + (win ? '.zip' : '.tar.gz'),
            'cerune-kit-' + version + '-' + target + '.tar.gz');
        if (target === 'x86_64-unknown-linux-gnu' || target === 'x86_64-pc-windows-msvc') {
            const stem = 'cerune-process-runtime-' + version + '-' + target;
            runtimes.push({target, stem});
            archives.push(stem + '.tar.gz');
        }
    }
    archives.push('Cerune-' + version + '-Setup-x64.exe', 'cerune-julia-4k.png', 'cerune-planet-8k.png');
    const paired = files => files.flatMap(file => [file, file + '.sha256']);
    const dist = [...paired(compilers), 'sha256.sum', 'cerune-lang-installer.ps1', 'cerune-lang-installer.sh'];
    const all = [...dist, ...paired(archives), ...runtimes.map(r => r.stem + '.json'),
        'cerune-process-runtime.json', 'dist-manifest.json'];
    return {dist, compilers, archives, runtimes, all};
}

function verify(dir, tag, commit) {
    assert.match(tag, /^v\d+\.\d+\.\d+$/);
    assert.match(commit, /^[a-f0-9]{40}$/);
    const version = tag.slice(1);
    const {dist, compilers, archives, runtimes, all} = inventory(version);
    const names = fs.readdirSync(dir).filter(n => !n.endsWith('-dist-manifest.json'));
    assert.deepEqual(names.sort(), all.sort(), 'incomplete or unexpected release inventory');
    const read = n => fs.readFileSync(path.join(dir,n));
    const json = n => JSON.parse(read(n));
    for (const n of names) {
        const entry = fs.lstatSync(path.join(dir, n));
        assert(entry.isFile() && entry.size > 0, n);
    }
    const manifest = json('dist-manifest.json');
    assert.equal(manifest.announcement_tag, tag);
    assert.equal(manifest.announcement_is_prerelease, false);
    assert.deepEqual(manifest.releases.map(r => [r.app_name, r.app_version]), [['cerune-lang',version]]);
    assert.deepEqual(Object.keys(manifest.artifacts).sort(), dist.sort());
    const hashes = new Map();
    for (const n of [...compilers,...archives]) {
        const sha = createHash('sha256').update(read(n)).digest('hex');
        hashes.set(n, sha);
        const parts = read(n + '.sha256').toString().trim().split(/\s+/);
        assert.deepEqual(parts,[sha,parts[1]?.startsWith('*') ? '*'+n : n],n);
    }
    const sums = read('sha256.sum').toString().trim().split(/\r?\n/);
    assert.deepEqual(sums.sort(),compilers.map(n => hashes.get(n)+' *'+n).sort());
    for (const n of compilers) {
        const record = manifest.artifacts[n];
        assert.equal(record.checksum, n+'.sha256');
        assert.equal(record.checksums.sha256, hashes.get(n), n);
    }
    const catalog = json('cerune-process-runtime.json');
    assert.equal(catalog.version, version);
    assert.equal(catalog.commit, commit);
    assert.equal(catalog.assets.length, runtimes.length);
    for (const {target, stem} of runtimes) {
        const entry = catalog.assets.find(x => x.target === target);
        assert.equal(entry.archive, stem+'.tar.gz');
        assert.equal(entry.metadata, stem+'.json');
        assert.equal(entry.checksum, entry.archive+'.sha256');
        const metadata = json(entry.metadata);
        assert.equal(entry.sha256, hashes.get(entry.archive));
        assert.equal(metadata.sha256, entry.sha256);
        assert.equal(metadata.archive, entry.archive);
        assert.equal(metadata.manifest.version, version);
        assert.equal(metadata.manifest.target, target);
        assert.deepEqual(metadata.manifest.source, {commit, dirty:false});
    }
    return names.length;
}
if (require.main === module) {
    const [dir, tag, commit] = process.argv.slice(2);
    console.log(tag, commit, verify(dir, tag, commit), 'release files verified');
}
module.exports = {verify, inventory};
