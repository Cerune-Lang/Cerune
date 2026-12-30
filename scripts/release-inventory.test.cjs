'use strict';
const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const {createHash} = require('node:crypto');
const {verify,inventory} = require('./release-inventory.cjs');

test('announcement needs the final manifest and every tested file from this commit', t => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cerune-inventory-'));
    t.after(() => fs.rmSync(dir, {recursive:true,force:true}));
    const write = (name,value) => fs.writeFileSync(path.join(dir,name),value);
    const json = (name,value) => write(name, JSON.stringify(value));
    const commit = 'a'.repeat(40);
    const version = '0.13.0';
    const {dist, compilers, archives, runtimes} = inventory(version);
    const manifest = {announcement_tag:'v'+version,announcement_is_prerelease:false,
        releases:[{app_name:'cerune-lang',app_version:version}],artifacts:{}};
    const check = () => verify(dir, 'v'+version, commit);
    const hash = n => createHash('sha256').update(n).digest('hex');
    for (const n of dist) {
        write(n,n);
        manifest.artifacts[n]={};
    }
    for (const n of [...compilers,...archives]) {
        write(n,n);
        write(n+'.sha256', hash(n)+'  '+n+'\n');
    }
    for (const n of compilers) {
        manifest.artifacts[n]={checksum:n+'.sha256',checksums:{sha256:hash(n)}};
    }
    write('sha256.sum',compilers.map(n=>hash(n)+' *'+n).join('\n'));
    const assets = runtimes.map(({target,stem})=>{
        const archive = stem+'.tar.gz';
        const sha256 = hash(archive);
        const metadata = stem+'.json';
        json(metadata,{archive,sha256,manifest:{target,version,source:{commit,dirty:false}}});
        return {archive,sha256,target,checksum:archive+'.sha256',metadata};
    });
    json('cerune-process-runtime.json',{version,commit,assets});
    json('global-dist-manifest.json',manifest);
    assert.throws(check,/incomplete/);
    json('dist-manifest.json',manifest);
    assert.equal(check(),43);
    const setup = 'Cerune-' + version + '-Setup-x64.exe';
    fs.unlinkSync(path.join(dir, setup));
    assert.throws(check, /incomplete/);
    write(setup, setup);
    write(setup + '.sha256', '0'.repeat(64) + '  ' + setup);
    assert.throws(check, /Cerune-0\.13\.0-Setup-x64/);
    write(setup + '.sha256', hash(setup) + '  ' + setup);
    assert.equal(check(), 43);
    const obsolete = 'cerune-lang-x86_64-apple-darwin.tar.xz';
    write(obsolete, 'unexpected compiler');
    assert.throws(check, /unexpected release inventory/);
    fs.unlinkSync(path.join(dir, obsolete));
    assert.throws(()=>verify(dir,'v'+version,'b'.repeat(40)));
    write('cerune-lang-installer.sh','');
    assert.throws(check);
    write('cerune-lang-installer.sh','installer');
    write(archives[0],'changed');
    assert.throws(check);
    write(archives[0],archives[0]);
    manifest.artifacts[compilers[0]].checksums.sha256='0'.repeat(64);
    json('dist-manifest.json',manifest);
    assert.throws(check);
});
