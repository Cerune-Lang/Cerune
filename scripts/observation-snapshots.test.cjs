'use strict';

const assert = require('node:assert/strict');
const {spawnSync} = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');

test('review one output, keep the others and detect a damaged manifest', t => {
    const tmp = fs.realpathSync(os.tmpdir());
    const root = fs.mkdtempSync(path.join(tmp, 'cerune-outputs-'));
    t.after(() => {
        assert.equal(path.dirname(fs.realpathSync(root)), tmp);
        assert.match(path.basename(root), /^cerune-outputs-\w{6}$/);
        fs.rmSync(root, {recursive: true});
    });
    const script = path.join(root, 'scripts/observation-snapshots.cjs');
    const base = path.join(root, 'tests/fixtures/observation');
    const review = path.join(root, 'review');
    fs.mkdirSync(path.dirname(script));
    fs.copyFileSync(require.resolve('./observation-snapshots.cjs'), script);
    const source = path.join(base, 'example');
    fs.mkdirSync(source, {recursive: true});
    fs.writeFileSync(path.join(source, 'source.ceru'), 'print(1);\n');
    const folder = path.join(review, 'example/expected');
    fs.mkdirSync(folder, {recursive: true});
    for (const file of ['asm.s', 'c.c', 'llvm.ll', 'qbe.ssa', 'wat.wat']) {
        fs.writeFileSync(path.join(folder, file), file + ' 青\n');
    }
    function run(expected, ...args) {
        const r = spawnSync(process.execPath, [script, ...args], {encoding: 'utf8'});
        assert.equal(r.status, expected, r.stderr);
    }
    run(0, 'pack', review);
    run(1, 'unpack', review);
    const file = path.join(folder, 'c.c');
    assert.equal(fs.readFileSync(file, 'utf8'), 'c.c 青\n');
    const unchanged = path.join(base, 'snapshots/asm.s.json.gz');
    const previous = fs.readFileSync(unchanged);
    fs.writeFileSync(file, 'bad\r\n');
    run(1, 'pack', review);
    run(0, 'check');
    fs.writeFileSync(file, 'new\n');
    run(0, 'pack', review);
    assert.deepEqual(fs.readFileSync(unchanged), previous);
    const out = path.join(root, 'output');
    run(0, 'unpack', out);
    assert.equal(fs.readFileSync(path.join(out, 'example/expected/c.c'), 'utf8'), 'new\n');
    fs.writeFileSync(path.join(base, 'snapshots/SHA256SUMS'), '');
    run(1, 'check');
});
