'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {createHash} = require('node:crypto');

const counter = {app: 'count', entry: 'src/main.ceru', candidateCase: 'next-negative',
    args: ['-2'], stdin: '', stdout: '-1\n',
    routes: ['count-unit/hir', 'next-negative/vm', ...['hir','mir','ssa','vm'].map(r => 'next-overflow/' + r)]};
const lineSize = {app: 'line-size', entry: 'app/measure.ceru', candidateCase: 'utf8-line',
    args: [], stdin: '桜\r\n', stdout: '5\n', routes: ['utf8-line/hir', 'utf8-line/vm', 'eof/hir']};

function hash(file) { return createHash('sha256').update(fs.readFileSync(file)).digest('hex'); }

function testProjectDistributions(run, exe, target, linker, out, env) {
    assert(linker && path.isAbsolute(linker) && fs.statSync(linker).isFile(), 'CERUNE_SMOKE_CLANG must name an absolute Clang executable');
    const lineDir = path.join(out, 'line-tools');
    const fixture = path.join(__dirname, '../examples/project_line_size');
    fs.mkdirSync(path.join(lineDir, 'app'), {recursive: true});
    for (const file of ['Cerune.toml','Cerune.test.toml','Cerune.release.toml',lineSize.entry])
        fs.copyFileSync(path.join(fixture, file), path.join(lineDir, file));

    const evidence = path.join(out, 'project-distributions');
    fs.mkdirSync(evidence);
    for (const [sample, cwd] of [[counter, path.join(out, 'counter')], [lineSize, lineDir]]) {
        const {app, entry, args, stdin, stdout, candidateCase, routes} = sample;
        const dir = path.join(evidence, app);
        fs.mkdirSync(dir);
        const receipt = path.join(dir, 'candidate.json');
        const archive = path.join(dir, app + '.tar.gz');
        const cli = (args, environment = env) => {
            const result = run(exe, ['project', ...args], environment, cwd);
            assert.equal(result.stderr, '', app + ' diagnostics');
            return result.stdout;
        };
        const options = ['--manifest','Cerune.toml','--tests','Cerune.test.toml','--release','Cerune.release.toml','--target',target];
        const plan = JSON.parse(cli(['release','plan',...options,'--json']));
        assert.equal(plan.application, app);
        assert.equal(plan.entry, entry);
        assert.equal(plan.target, target);
        // Clang may need the system linker. All Cerune commands use the extracted compiler.
        cli(['build','native',app,'--manifest','Cerune.toml','--allow-read','.','--target',target,'--linker',linker,'-o','built'], process.env);
        const verified = JSON.parse(cli(['release','verify',...options,'--allow-read','.','--build','built','--receipt',receipt,'--json']));
        assert.deepEqual(verified, JSON.parse(fs.readFileSync(receipt)));
        assert.deepEqual(verified.plan, plan);
        assert.deepEqual(verified.required_runs.map(r => r.case + '/' + r.route), routes);
        for (const {result, case: name} of verified.required_runs) {
            assert.equal(result.status, 'PASS');
            if (name === 'next-overflow') {
                assert.deepEqual(result.stop, {family:'runtime-v1',code:'integer-overflow',source:'src/counter.ceru',line:1,column:41});
                assert.equal(result.stdout_bytes, Buffer.byteLength('counting\n'));
                assert.equal(result.first_difference, null);
                assert.equal(plan.required_tests.find(t => t.case === name).expect.stdout, 'counting\n');
            }
        }
        const distribution = JSON.parse(cli(['release','package','--receipt',receipt,'--build','built','--archive',archive,'--json']));
        const extracted = distribution.extracted;
        const observed = {stdout, stderr:'', exit_code:0};
        assert.equal(distribution.schema, 'cerune-project-release-distribution-v1');
        assert.equal(distribution.target, target);
        assert.equal(distribution.application, app);
        assert.equal(distribution.verification_sha256, hash(receipt));
        assert.equal(distribution.archive_sha256, hash(archive));
        for (const run of [verified.candidate, extracted]) {
            assert.equal(run.case, candidateCase);
            assert.deepEqual(run.args, args);
            assert.equal(run.stdin, stdin);
            assert.deepEqual(run.observed, observed);
        }
        const binary = target === 'x86_64-pc-windows-msvc' ? 'program.exe' : 'program';
        assert.equal(extracted.entry, 'build/' + binary);
        assert.equal(extracted.executable_sha256, hash(path.join(cwd,'built',binary)));
        assert.equal(extracted.executable_sha256, verified.candidate.sha256);
        assert.equal(extracted.build_manifest_sha256, hash(path.join(cwd,'built','manifest.json')));
        assert.equal(extracted.build_manifest_sha256, verified.candidate.build_manifest_sha256);
        fs.writeFileSync(path.join(dir,'distribution.json'), JSON.stringify(distribution, null, 2) + '\n', {flag:'wx'});
    }
}
module.exports = {testProjectDistributions};
