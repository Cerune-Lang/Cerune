'use strict';
// Test a packaged compiler. Each process has one named target, no fallback.
const assert = require('node:assert/strict');
const {spawnSync} = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const [compiler,api,device] = process.argv.slice(2);
const work = fs.mkdtempSync(path.join(os.tmpdir(), 'cerune-compute-'));
let test = 0;
function check(source, columns, expected, opts = []) {
    const file = path.join(work,'function.ceru');
    const input = path.join(work,'columns.json');
    const obs = path.join(work,String(++test));
    fs.writeFileSync(file,source);
    fs.writeFileSync(input,JSON.stringify(columns));
    const args = ['compute',file,'--function','f','--input',input,'--backend','compare',
        '--gpu-api',api,'--gpu-device',device,'--workers','3','--observe',obs,...opts];
    const r = spawnSync(compiler,args,{encoding:'utf8',timeout:60000,windowsHide:true,env:{...process.env,XDG_RUNTIME_DIR:work}});
    assert.ifError(r.error);
    assert.equal(r.status,Array.isArray(expected)?0:1,source+'\n'+r.stderr);
    const log = JSON.parse(fs.readFileSync(path.join(obs,'compute.json')));
    assert.equal(log.comparison?.exact,columns[0].length,source+'\n'+r.stderr);
    assert.equal(log.device.api.toLowerCase(),api);
    assert.equal(log.device.kind==='Cpu',device==='software');
    assert.equal(log.groups,Math.ceil(columns[0].length/64));
    assert.equal(log.read_bytes,8*columns[0].length);
    if (Array.isArray(expected)) {
        assert.deepEqual(JSON.parse(r.stdout),expected,source);
    } else {
        assert.equal(r.stdout,'');
        assert.equal(log.stop.lane,expected.lane);
        assert.equal(log.stop.fault.reason,expected.reason);
        const {start,end}=log.stop.fault.origin;
        assert.equal(source.slice(start,end),expected.expression);
        assert.equal(log.failures_total,expected.total);
    }
}
try {
    const xs=Array.from({length:129},(_,i)=>i-64);
    const fold=['--ssa','--pass','ssa-const-fold-v1'];
    const scale='fn f(x:i32,y:bool)->i32{if (y){k:i32=2*3;return x*k+1;}return x;} print(99);';
    check(scale,[xs,xs.map(x=>x>0)],xs.map(x=>x>0?x*6+1:x),fold);
    check(scale,[[],[]],[],fold);
    check('fn f(a:u8,b:u8)->u8{return u8((u16(a)+u16(b))/2);}',[[240,40,100,255],[80,200,180,255]],[160,120,140,255]);
    check('fn f(l:f32,c:f32,r:f32)->f32{return c+0.25*(l-2.0*c+r);}',[[0,0,16],[0,16,0],[16,0,0]],[4,8,4]);
    check('fn f(x:i32,y:i32)->bool{return y!=0 && x/y>0;}',[[10,-10,10],[0,2,2]],[false,false,true]);
    check('fn f(a:i32,b:i32)->i32{return a%b;}',[[-2147483648,-11,11],[-1,3,-3]],[0,-2,2]);
    check('fn f(x:u32)->u32{mut y:u32=x;if(x>9){y=x-10;}return y;}',[[0,9,10,4294967295]],[0,9,0,4294967285]);
    check('fn f(x:u32,y:u32)->u32{return x*y;}',[[4294967295,65535,65536,65537,0],[1,65535,65535,65535,4294967295]],[4294967295,4294836225,4294901760,4294967295,0]);
    const invalid=Array(130).fill(120);
    invalid[64]=256; invalid[65]=-1; invalid[129]=500;
    check('fn f(x:i32)->u8{return u8(x);}',[invalid],{lane:64,reason:'integer-conversion-out-of-range',expression:'u8(x)',total:3});
    check('fn f(x:i32,y:i32)->i32{return x/y;}',[[10,-2147483648,20],[1,-1,0]],{lane:1,reason:'division-overflow',expression:'x/y',total:2});
    check('fn f(x:i32,y:i32)->i32{return x/y;}',[[10,-2147483648,20],[0,-1,0]],{lane:0,reason:'division-by-zero',expression:'x/y',total:3});
    for (const [type,op,a,b] of [
        ['i8','+',127,1], ['i16','-',-32768,1], ['i32','+',2147483647,1], ['i32','-',-2147483648,1],
        ['i32','*',-2147483648,-1], ['i32','*',50000,50000], ['u32','*',4294967295,2], ['u32','+',4294967295,1], ['u32','*',65536,65536], ['u32','*',65538,65535]
    ]) {
        const expression='x'+op+'y';
        check('fn f(x:'+type+',y:'+type+')->'+type+'{return '+expression+';}',[[0,a],[0,b]],
            {lane:1,reason:'integer-overflow',expression,total:1});
    }
    console.log(api,device,test,'compute cases matched the SSA executor and known results');
} finally {
    fs.rmSync(work,{recursive:true,force:true});
}
