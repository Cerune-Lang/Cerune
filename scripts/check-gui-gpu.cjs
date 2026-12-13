'use strict';
// Exercise a built host offscreen. The device class must be chosen explicitly.
const assert = require('node:assert/strict');
const {spawnSync} = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');

const [host, api, device, font] = process.argv.slice(2);
assert(['vulkan','metal','dx12'].includes(api));
assert(['hardware','software'].includes(device));
const runtime = fs.mkdtempSync(path.join(os.tmpdir(), 'cerune-raster-'));
function run(input, options, success = true) {
    const r = spawnSync(host, ['--film','35x23', ...(font ? ['--font', font] : []), ...options], {
        input, timeout: 60000, windowsHide: true,
        env: {...process.env, XDG_RUNTIME_DIR: runtime}
    });
    assert.ifError(r.error);
    assert.equal(r.status, success ? 0 : 1, r.stderr.toString());
    return {pixels:r.stdout, log:r.stderr.toString()};
}
function command(op, args = [], color = 0, text = '') {
    const header = [op, ...args, ...Array(6-args.length).fill(0), color, Buffer.byteLength(text)];
    return JSON.stringify(header) + '\n' + text + '\n';
}
function frame(...ops) {
    return command(100,[0x3b4567]) + command(20,[0,35,23]) + ops.join('') + command(11) + command(101);
}
const shapes = frame(
    command(21,[-2,-3,32,20],0xedfeff),
    command(26,[1,1,19,18,7],0x065768),
    command(27,[53]),
    command(22,[16,14,8],0x33ffff),
    command(23,[-2,-1,21,17,5],0xdf7801),
    command(23,[-8191,-8191,8191,8191,2],0x7fff67),
    command(23,[4,4,4,4,1],0xff),
    command(24,[19,7,32,3,33,22],0xef6721),
    command(24,[2,2,3,3,4,4],0x101010),
    command(25,[4,20,11],0x1000,'A9'),
    command(27,[0]), command(22,[12,12,8],0x10));
const input = frame() + shapes + frame(command(22,[1,0,2],0xffffff));
const flags = ['--gpu-api',api,'--gpu-device',device];
const records = (log, prefix) => log.split(/\r?\n/).filter(l => l.startsWith(prefix)).map(l => JSON.parse(l.slice(prefix.length)));
try {
    const orders = [];
    for (const style of [[], ['--smooth']]) {
        const cpu = run(input, style);
        const gpu = run(input, [...style,'--renderer','gpu',...flags]);
        const both = run(input, [...style,'--renderer','compare',...flags,'--tolerance','0','--observe']);
        assert.equal(cpu.pixels.length, 35*23*3*3);
        assert(cpu.pixels.equals(gpu.pixels) && cpu.pixels.equals(both.pixels));
        const [info] = records(both.log, 'renderer-v1 ');
        assert.equal(info.device.api.toLowerCase(), api);
        assert.equal(info.device.kind === 'Cpu', device === 'software');
        assert.match(info.device.shader_sha256, /^[0-9a-f]{64}$/);
        const passes = records(both.log, 'raster-v1 ');
        assert.equal(passes.length, 3);
        passes.forEach((p,i) => {
            assert.equal(p.frame,i);
            assert.equal(p.pass,i);
            assert.equal(p.comparison.exact,true);
            assert.equal(p.comparison.different_pixels,0);
            assert.equal(p.comparison.over_tolerance,0);
            assert.equal(p.read_bytes,35*23*4);
            for (const field of ['cpu_ns','dispatch_ns','upload_ns','read_ns']) assert(p[field] >= 0);
        });
        orders.push(passes[1].order_sha256);
        console.log(info.device.api, info.device.kind, style.length ? 'smooth' : 'integer', 'exact');
    }
    assert.notEqual(orders[0], orders[1]);
    const bad = run(shapes + frame(command(22,[50000,10,5],1)), ['--renderer','gpu',...flags], false);
    assert.match(bad.log,/frame 1 GPU: command 2: coordinates/);
    assert(bad.pixels.equals(run(shapes,[]).pixels));
    for (const opts of [['--renderer','gpu'], ['--gpu-api',api], ['--renderer','gpu',...flags,'--tolerance','1'],
        ['--renderer','compare',...flags,'--tolerance','256'], ['--renderer','gpu',...flags,'--gpu-api',api],
        ['--renderer','gpu','--gpu-api','unsupported']]) {
        assert.equal(run(input,opts,false).pixels.length,0);
    }
} finally {
    fs.rmdirSync(runtime);
}
