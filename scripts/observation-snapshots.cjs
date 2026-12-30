'use strict';

// The checked-in text is the reference. This tool never runs a compiler.
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');
const {gzipSync, gunzipSync} = require('node:zlib');

const root = path.resolve(__dirname, '../tests/fixtures/observation');
const directory = path.join(root, 'snapshots');
const files = ['asm.s', 'c.c', 'llvm.ll', 'qbe.ssa', 'wat.wat'];
const digest = data => crypto.createHash('sha256').update(data).digest('hex');
const archive = file => path.join(directory, file + '.json.gz');
const sums = path.join(directory, 'SHA256SUMS');
const limit = 8 * 1024 * 1024;

function verifyCase(name) {
    assert(/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(name) && name !== 'i64-addition'
        && fs.statSync(path.join(root, name, 'source.ceru')).isFile(), 'Invalid case ' + name);
}

function readSnapshots() {
    const cases = new Map();
    for (const file of files) {
        const data = gunzipSync(fs.readFileSync(archive(file)), {maxOutputLength: limit});
        const entries = JSON.parse(new TextDecoder('utf-8', {fatal: true}).decode(data));
        for (const [name, text] of Object.entries(entries)) {
            verifyCase(name);
            assert(typeof text === 'string' && text.endsWith('\n') && !text.includes('\r'));
            if (!cases.has(name)) cases.set(name, new Map());
            cases.get(name).set(file, text);
        }
    }
    const lines = [];
    for (const name of [...cases.keys()].sort()) {
        assert.equal(cases.get(name).size, files.length, 'Missing output for ' + name);
        for (const [file, text] of cases.get(name)) {
            lines.push(digest(text) + '  ' + name + '/expected/' + file + '\n');
        }
    }
    assert(lines.length > 0);
    assert.equal(lines.join(''), fs.readFileSync(sums, 'utf8'), 'Snapshot checksum mismatch');
    return cases;
}

function unpack(folder) {
    const cases = readSnapshots();
    fs.mkdirSync(folder); // A caller must choose a fresh directory.
    for (const [name, outputs] of cases) {
        const dir = path.join(folder, name, 'expected');
        fs.mkdirSync(dir, {recursive: true});
        for (const [file, text] of outputs) {
            fs.writeFileSync(path.join(dir, file), text, {flag: 'wx'});
        }
    }
}

function pack(folder) {
    const names = fs.readdirSync(folder).sort();
    assert(names.length > 0);
    const entries = new Map(files.map(file => [file, new Map()]));
    const lines = [];
    for (const name of names) {
        verifyCase(name);
        const dir = path.join(folder, name, 'expected');
        assert.deepEqual(fs.readdirSync(dir).sort(), files);
        for (const file of files) {
            const data = fs.readFileSync(path.join(dir, file));
            const text = data.toString('utf8');
            assert(Buffer.from(text).equals(data) && text.endsWith('\n') && !text.includes('\r'),
                'Expected UTF-8 with LF in ' + name + '/' + file);
            entries.get(file).set(name, text);
            lines.push(digest(data) + '  ' + name + '/expected/' + file + '\n');
        }
    }
    const updates = [];
    for (const [file, rows] of entries) {
        const bytes = Buffer.from(JSON.stringify(Object.fromEntries(rows)));
        assert(bytes.length <= limit);
        // Keep untouched backends byte-identical even across zlib versions.
        if (fs.existsSync(archive(file))
            && gunzipSync(fs.readFileSync(archive(file)), {maxOutputLength: limit}).equals(bytes)) continue;
        updates.push([archive(file), gzipSync(bytes, {level: 9})]);
    }
    fs.mkdirSync(directory, {recursive: true});
    for (const [file, data] of updates) fs.writeFileSync(file, data);
    fs.writeFileSync(sums, lines.join(''));
}

const [command, folder, ...extra] = process.argv.slice(2);
assert(extra.length === 0);
if (command === 'unpack' && folder) unpack(folder);
else if (command === 'pack' && folder) pack(folder);
else if (command !== 'check' || folder) {
    throw new Error('Usage: node scripts/observation-snapshots.cjs check | unpack <new-dir> | pack <reviewed-dir>');
}
console.log('Verified ' + readSnapshots().size * files.length + ' outputs.');
