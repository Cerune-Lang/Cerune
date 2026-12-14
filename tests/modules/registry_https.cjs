// Start a private HTTPS registry, then stop it before verifying the consumer project.
const assert = require('assert').strict;
const fs = require('fs').promises;
const path = require('path');
const https = require('https');
const { createHash } = require('crypto');
const { execFile } = require('child_process');
const { promisify } = require('util');
const exec = promisify(execFile);
const digest = data => createHash('sha256').update(data).digest('hex');

async function test(root, cerune, curl) {
    const example = path.resolve(__dirname, '../../examples/project_dependencies');
    const cli = (...args) => exec(cerune, ['project', ...args], { cwd: root, timeout: 45000 });
    const inWorkspace = name => path.join(root, name);
    await fs.writeFile(inWorkspace('test.cnf'), [
        '[req]', 'distinguished_name=subject', 'x509_extensions=extensions',
        '[subject]', '[extensions]', 'subjectAltName = IP:127.0.0.1', 'basicConstraints = critical, CA:TRUE',
        'keyUsage = critical, keyCertSign, digitalSignature, keyEncipherment', 'extendedKeyUsage = serverAuth',
    ].join('\n'));
    await exec('openssl', ['req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '1',
        '-config', inWorkspace('test.cnf'), '-subj', '/CN=localhost', '-keyout', inWorkspace('key.pem'), '-out', inWorkspace('ca.pem')]);
    const file = 'units #% 製品.cerupkg';
    const library = path.join(example, 'packages/temperature');
    await cli('pack', '--manifest', path.join(library, 'Cerune.toml'), '--allow-read', library, '-o', file);
    await cli('catalog', '--allow-read', '.', '-o', 'published.json', file);
    const index = await fs.readFile(inWorkspace('published.json'));
    const archive = await fs.readFile(inWorkspace(file));
    const catalog = '/published/index.json';
    const artifact = '/published/' + encodeURIComponent(file);
    const hits = [];
    const routes = new Map();
    const server = https.createServer({ key: await fs.readFile(inWorkspace('key.pem')), cert: await fs.readFile(inWorkspace('ca.pem')) },
        (req, res) => {
            hits.push(req.url);
            const [code, body, headers] = routes.get(req.url) || [404, 'absent', {}];
            res.writeHead(code, headers);
            res.end(body);
        });
    await new Promise((resolve, reject) => {
        server.once('error', reject);
        server.listen(0, '127.0.0.1', resolve);
    });
    const origin = 'https://127.0.0.1:' + server.address().port;
    const pull = (url, name, range, ca) => cli('fetch', '--allow-registry', url, '--package', 'temperature',
        '--require', range, '--curl', curl, ...(ca ? ['--ca-file', inWorkspace('ca.pem')] : []), '-o', name);
    const reject = async (url, range, ca, message, requests) => {
        hits.length = 0;
        await assert.rejects(pull(url, 'failed.pkg', range, ca), e => {
            assert.equal(e.stdout, '');
            assert.ok(message.test(e.stderr), e.stderr);
            return true;
        });
        assert.deepEqual(hits, requests);
        await assert.rejects(fs.stat(inWorkspace('failed.pkg')), {code: 'ENOENT'});
    };
    try {
        routes.set(catalog, [200, index]);
        routes.set(artifact, [200, archive]);
        await reject(origin.replace('https:', 'http:') + catalog, '^1', true, /HTTPS catalog/, []);
        await reject(origin + catalog, '^1', false, /transfer failed/, []);
        await reject(origin + catalog, '^2', true, /no catalog release/, [catalog]);
        await reject(origin + catalog, '???', true, /version requirement/, []);
        routes.set(catalog, [302, '', { Location: origin + '/unexpected' }]);
        await reject(origin + catalog, '^1', true, /HTTP 302/, [catalog]);
        routes.set(catalog, [200, Buffer.alloc(65537)]);
        await reject(origin + catalog, '^1', true, /exceeds 65536 bytes/, [catalog]);
        routes.set(catalog, [200, index]);
        routes.set(artifact, [307, '', { Location: origin + '/elsewhere' }]);
        await reject(origin + catalog, '^1', true, /HTTP 307/, [catalog, artifact]);
        routes.set(artifact, [200, 'different contents']);
        await reject(origin + catalog, '^1', true, /SHA-256 mismatch/, [catalog, artifact]);
        const modified = JSON.parse(index);
        modified.releases[0].version = '1.2.0';
        routes.set(catalog, [200, JSON.stringify(modified)]);
        routes.set(artifact, [200, archive]);
        await reject(origin + catalog, '^1', true, /name or version differs/, [catalog, artifact]);
        routes.set(catalog, [200, index]);
        hits.length = 0;
        const result = JSON.parse((await pull(origin + catalog, 'temperature.cerupkg', '^1.0', true)).stdout);
        assert.deepEqual(hits, [catalog, artifact]);
        assert.equal(result.acquisition.catalog_sha256, digest(index));
        assert.equal(result.acquisition.catalog_url, origin + catalog);
        assert.equal(result.acquisition.package_url, origin + artifact);
        assert.equal(result.acquisition.require, '^1.0');
        assert.equal(result.version, '1.0.0');
        assert.equal(result.package, 'temperature');
        assert.equal(result.sha256, digest(archive));
        assert.deepEqual(await fs.readFile(inWorkspace('temperature.cerupkg')), archive);
        await assert.rejects(pull(origin + catalog, 'temperature.cerupkg', '^1', true), e => /new source package/.test(e.stderr));
        assert.deepEqual(hits, [catalog, artifact]);
    } finally {
        await new Promise(resolve => server.close(resolve));
    }
    await fs.mkdir(inWorkspace('src'));
    await fs.copyFile(path.join(example, 'src/main.ceru'), inWorkspace('src/main.ceru'));
    await fs.copyFile(path.join(example, 'Cerune.test.toml'), inWorkspace('Cerune.test.toml'));
    const manifest = (await fs.readFile(path.join(example, 'Cerune.catalog.toml'), 'utf8'))
        .replace('name = "weather"', 'name = "weather"\nlock-dependencies = true');
    await fs.writeFile(inWorkspace('Cerune.toml'), manifest);
    await cli('catalog', '--allow-read', '.', '-o', 'temperature-catalog.json', 'temperature.cerupkg');
    await cli('lock', '--manifest', 'Cerune.toml', '--allow-read', '.', '-o', 'Cerune.lock');
    await fs.unlink(inWorkspace('temperature-catalog.json'));
    const graph = JSON.parse((await cli('graph', 'report', '--manifest', 'Cerune.toml', '--allow-read', '.', '--json')).stdout);
    const pin = await cli('lock', '--manifest', 'Cerune.toml', '--allow-read', '.', '--check', '--json');
    assert.equal(JSON.parse(pin.stdout).locked_sha256, graph.sources.dependency_lock_sha256);
    const location = graph.packages['.'].dependencies.units;
    assert.equal(graph.catalog_selections.units.release.sha256, graph.packages[location].archive_sha256);
    assert.equal(graph.catalog_selections.units.release.package, 'temperature');
    assert.equal(graph.imports[0].path, 'pkg:units::degrees');
    assert.ok(graph.packages[location].source_ids.includes(graph.imports[0].to));
    const checked = await cli('test', '--manifest', 'Cerune.toml', '--tests', 'Cerune.test.toml', '--allow-read', '.', '--json');
    const report = JSON.parse(checked.stdout);
    const runs = report.tests['room-temperature'].runs;
    assert.deepEqual(runs.map(r => r.route), ['hir', 'mir', 'ssa', 'vm']);
    for (const { result } of runs) {
        assert.equal(result.source_sha256, graph.sources.source_sha256);
        assert.equal(result.dependency_lock_sha256, graph.sources.dependency_lock_sha256);
    }
    assert.ok(runs.every(r => r.result.status === 'PASS'));
    assert.equal((await cli('run', 'report', '--manifest', 'Cerune.toml', '--allow-read', '.')).stdout, '68\n');
}

test(process.argv[4], process.argv[2], process.argv[3]).catch(e => {
    console.error(e);
    process.exitCode = 1;
});
