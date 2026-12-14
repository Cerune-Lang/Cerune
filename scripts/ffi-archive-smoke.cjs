'use strict';

const assert = require('node:assert/strict');
const {createHash} = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');

function testPackagedFfi(run, exe, env, out) {
    const root = path.join(__dirname, '..');
    const windows = process.platform === 'win32';
    const library = path.join(out, windows ? 'probe.dll' : process.platform === 'darwin' ? 'libprobe.dylib' : 'libprobe.so');
    const compile = windows ? ['-shared'] : ['-fPIC', process.platform === 'darwin' ? '-dynamiclib' : '-shared'];
    run(windows ? 'clang' : 'cc', [...compile, path.join(root, 'tests/fixtures/ffi/probe.c'), '-o', library], process.env, out);

    const config = path.join(out, 'bindings.json');
    const scalar = (name, parameters, result) => ({name, library, symbol: name, abi: 'C', parameters, result});
    const functions = [
        scalar('mixed', ['i8', 'u16', 'i32', 'u64', 'f32', 'f64'], 'f64'),
        scalar('mark', [], 'void'), scalar('count_calls', [], 'u64'),
        scalar('echo_u64', ['u64'], 'u64'), scalar('count_releases', [], 'u64'),
        {name: 'full', library, symbol: 'copy_buffer', abi: 'cerune-buffer-v1'},
        {name: 'partial', library, symbol: 'copy_owned', abi: 'cerune-owned-v1',
            context: 'partial', release: 'release_output'},
    ];
    fs.writeFileSync(config, JSON.stringify({schema: 'cerune-ffi-v1', functions}), {flag: 'wx'});
    const example = name => fs.readFileSync(path.join(root, 'examples/ffi', name + '.ceru'), 'utf8');
    const source = path.join(out, 'calls.ceru');
    fs.writeFileSync(source, example('bytes') + `
extern "C" fn count_releases() -> u64;
extern "C" fn count_calls() -> u64;
print(count_releases());
args: = [ffi::Value::U64 { value: 18446744073709551615u64 }];
print(ffi::call("echo_u64", borrow args).value);
print(count_calls());
`, {flag: 'wx'});
    const expected = 'Ok{}\nCerune{}\n0\n4\n[0, 255, 13, 10]\nfalse\nCallFailed{}\nC{}\n-7\n2\n[0, 255]\ntrue\n1\nU64{value: 18446744073709551615}\n3\n';
    const project = path.join(root, 'examples/ffi');
    const app = ['probe', '--manifest', path.join(project, 'Cerune.toml')];
    const policy = fs.readFileSync(path.join(project, 'Cerune.permissions.toml'));
    const digest = createHash('sha256').update(policy).digest('hex');
    const plan = JSON.parse(run(exe, ['project', 'plan', ...app, '--json'], env, out).stdout);
    assert.equal(plan.run_permissions.sha256, digest);
    assert.deepEqual(plan.run_permissions['ffi-targets'], ['count_calls', 'mark', 'mixed']);
    let reference;
    for (const [id, route, ...flags] of [['hir', 'run'], ['mir', 'run-mir'], ['ssa', 'run-mir', '--ssa'], ['vm', 'run-vm']]) {
        const cli = (file, ...options) => {
            const result = run(exe, [route, file, ...flags, '--ffi-config', config, ...options], env, out);
            assert.equal(result.stderr, '', id + ' FFI diagnostics');
            return result.stdout;
        };
        const mixed = cli(path.join(project, 'mixed.ceru'));
        assert.equal(mixed, '0\n7.75\n2\n');
        const executed = run(exe, ['project', 'run', ...app, '--allow-read', project, '--route', id,
            '--permissions-sha256', digest, '--ffi-config', config], env, out);
        assert.equal(executed.stderr, '', id + ' project FFI diagnostics');
        assert.equal(executed.stdout, mixed, id + ' project and single-file FFI');
        assert.equal(cli(source), expected, id);
        const trace = path.join(out, id + '.jsonl');
        assert.equal(cli(source, '--trace', trace), expected, id);
        const calls = fs.readFileSync(trace, 'utf8').trim().split(/\r?\n/).map(line => JSON.parse(line))
            .filter(e => e.event === 'ffi-bytes' || e.event === 'ffi');
        assert.equal(calls.length, 5);
        const program = fs.readFileSync(source);
        for (const [call, owner, n, code, release, status] of [
            [calls[0], 'cerune', 4, 0, null, 'ok'],
            [calls[1], 'c', 2, -7, 0, 'ffi-call-failed'],
        ]) {
            assert.equal(call.event, 'ffi-bytes');
            assert.equal(call.owner, owner);
            assert.equal(call.input, 4);
            assert.equal(call.capacity, 4);
            assert.equal(call.processed, n);
            assert.equal(call.written, n);
            assert.equal(call.copied, n);
            assert.equal(call.code, code);
            assert.equal(call.release_code, release);
            assert.equal(call.status, status);
            assert.equal(program.subarray(call.start, call.end).toString(), 'ffi::call_bytes(name, borrow data, 4u64)');
        }
        assert(calls.every(c => Number.isInteger(c.node) && c.start < c.end));
        reference ??= calls;
        assert.deepEqual(calls, reference, id + ' FFI sites and results');
    }
    return reference;
}

module.exports = {testPackagedFfi};
