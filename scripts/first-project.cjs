'use strict';
const assert = require('node:assert/strict');
const {spawnSync} = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');

const [binary, directory, version] = process.argv.slice(2);
assert(binary && directory && version && process.argv.length === 5,
    'usage: node scripts/first-project.cjs <compiler> <new-directory> <version>');
const compiler = path.resolve(binary);
const root = path.resolve(directory);
const project = path.join(root, 'hello');
function run(cwd, ...args) {
    const result = spawnSync(compiler, args, {cwd, encoding: 'utf8', windowsHide: true, timeout: 120000});
    if (result.error) throw result.error;
    assert.equal(result.status, 0, args.join(' ') + '\n' + result.stderr + result.stdout);
    assert.equal(result.stderr, '', args.join(' '));
    return result.stdout;
}

fs.mkdirSync(root);
assert.equal(run(root, '--version'), 'cerune ' + version + '\n');
assert.match(run(root, 'doctor'), /^kit: [\w-]+ \([1-9]\d* files verified\)$/m);
fs.writeFileSync(path.join(root, 'hello.ceru'), 'print("Hello, Cerune!");\n', {flag: 'wx'});
assert.equal(run(root, 'run', 'hello.ceru'), 'Hello, Cerune!\n');
run(root, 'project', 'init', 'hello');

const manifest = ['--manifest', 'Cerune.toml'];
const read = ['--allow-read', '.'];
assert.match(run(project, 'project', 'list', ...manifest), /^count\tapplication\tsrc\/main\.ceru\t\(default\)$/m);
assert.match(run(project, 'project', 'check', ...manifest, ...read), /^OK\tcount\tsrc\/main\.ceru$/m);
assert.equal(run(project, 'project', 'run', 'count', ...manifest, ...read), '5\n');
const tests = run(project, 'project', 'test', ...manifest, '--tests', 'Cerune.test.toml', ...read);
assert.equal(tests.match(/^PASS\t/gm)?.length, 6, tests);
for (const source of ['src/main.ceru', 'src/counter.ceru', 'tests/count.ceru', 'tests/overflow.ceru']) {
    run(project, 'project', 'fmt', source, ...manifest, ...read, '--check');
}
console.log('Cerune ' + version + ' verified the kit, ran hello.ceru and checked the first project.');
