// Run from the repository root with Node 22+, Clang and the Windows host.
import { execFileSync } from 'node:child_process';
import { crc32 } from 'node:zlib';
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { performance } from 'node:perf_hooks';

const scratch = mkdtempSync('target/gallery-');
const compiler = process.env.CERUNE || 'target/debug/cerune.exe';
const gui = process.env.CERUNE_GUI || 'tools/gui/native/target/release/cerune-gui.exe';
const clang = process.env.CERUNE_GUI_LINKER;
assert.ok(clang, 'Set CERUNE_GUI_LINKER to the absolute path of clang.exe');
const run = (program, args, input) => execFileSync(program, args, {
  input, windowsHide:true, timeout:120000, maxBuffer:16*1024*1024
});
const build = (source,name) => {
  const dir = join(scratch,name);
  run(compiler,['build','native',source,'--target','x86_64-pc-windows-msvc','--linker',clang,'-o',dir]);
  return join(dir,'program.exe');
};
const replay = (program,script,...args) => run(gui,['--size','680x620','--replay',script,...args,'--program',program,'--']);

function word(n) {
  const data = Buffer.alloc(4);
  data.writeUInt32BE(n);
  return data;
}
function chunk(type,data) {
  const payload = Buffer.concat([Buffer.from(type),data]);
  return Buffer.concat([word(data.length),payload,word(crc32(payload))]);
}
// Preserve the PNG encoder's compressed scanlines. Play twice, then stop.
function animate(images,delay) {
  const first = images[0];
  const out = [first.subarray(0,33),chunk('acTL',Buffer.concat([word(images.length),word(2)]))];
  let seq = 0;
  for (const image of images) {
    assert.ok(image.subarray(0,33).equals(first.subarray(0,33)));
    out.push(chunk('fcTL',Buffer.concat([word(seq++),image.subarray(16,24),word(0),word(0),Buffer.from([0,delay,0,100,0,0])])));
    for (let i=33; i<image.length;) {
      const size = image.readUInt32BE(i);
      if (image.toString('ascii',i+4,i+8)==='IDAT') {
        const data = image.subarray(i+8,i+8+size);
        out.push(image===first ? chunk('IDAT',data) : chunk('fdAT',Buffer.concat([word(seq++),data])));
      }
      i += size+12;
    }
  }
  return Buffer.concat([...out,chunk('IEND',Buffer.alloc(0))]);
}

const assets = join(scratch,'images');
mkdirSync(assets);
console.log(assets);
const gallery = ['studio','waves','skip','bloom','tides','solstice','koi','halo','cut'];
const only = process.argv.find(arg=>arg.startsWith('--only='))?.slice(7);
if (only !== undefined) assert.ok(gallery.includes(only),'unknown gallery example');
for (const name of only ? [only] : gallery) {
  const paint = ['koi','halo','cut'].includes(name) ? ['--smooth'] : [];
  const base = 'examples/gallery/'+name;
  const app = build(base+'.ceru',name);
  const prefs = join(scratch,name+'.json');
  replay(app,base+'.txt','--out',app+'.frames','--settings',prefs,...paint);
  for (const id of name==='studio' ? ['studio','night'] : [name]) {
    writeFileSync(join(assets,id+'.png'),readFileSync(join(app+'.frames',id+'.png')));
  }
  console.log('replayed',name);
  if (process.argv.includes('--animate') && ['waves','skip','koi','halo'].includes(name)) {
    const count = name==='skip' ? 24 : ['koi','halo'].includes(name) ? 36 : 18;
    const ids = Array.from({length:count},(_,i)=>String(i));
    const script = app+'.txt';
    writeFileSync(script,'click 2\n'+ids.map(i=>'save f'+i+'\n'+'tick\n'.repeat(name==='skip'?1:2)).join(''));
    replay(app,script,'--out',app+'.animation',...paint);
    writeFileSync(join(assets,name+'-motion.png'),animate(ids.map(i=>readFileSync(join(app+'.animation','f'+i+'.png'))),name==='koi'?16:name==='halo'?12:10));
  }
  if (name==='koi' && process.argv.includes('--measure')) {
    const script = app+'.bench';
    writeFileSync(script,'click 2\n'+'tick\n'.repeat(36)+'expect 36\n');
    const times = [[],[]];
    for (let i=0;i<6;i++) {
      for (const mode of i%2 ? [1,0] : [0,1]) {
        const start = performance.now();
        replay(app,script,...(mode ? paint : []));
        if (i) times[mode].push(Math.round(performance.now()-start));
      }
    }
    for (const [mode,values] of times.entries()) {
      console.log(mode?'smooth':'default',values,'median ms',values.toSorted((a,b)=>a-b)[2]);
    }
  }
  if (name==='koi' && process.argv.includes('--measure-browser')) {
    const {launch} = await import('./host.mjs');
    const browser = await launch({executable:app,args:[]});
    try {
      // Record DOM replacements only. The display refresh rate is outside the page.
      const times = await browser.page.evaluate(() => new Promise((resolve,reject)=>{
        const timeout = setTimeout(()=>reject(new Error('timer stalled')),30000);
        const main = document.querySelector('main');
        const samples = [];
        const watcher = new MutationObserver(()=>{
          samples.push(performance.now());
          if (samples.length === 37) {
            clearTimeout(timeout);
            watcher.disconnect();
            resolve(samples);
          }
        });
        watcher.observe(main,{childList:true});
        main.querySelector('input[type=checkbox]').click();
      }));
      const intervals = times.slice(1).map((t,i)=>t-times[i]).sort((a,b)=>a-b);
      assert.ok(browser.snapshot().filter(e=>e.kind==='tick').length >= 36);
      console.log('36 browser intervals ms (min, median, max)',
        [intervals[0],(intervals[17]+intervals[18])/2,intervals.at(-1)].map(n=>n.toFixed(1)));
    } finally {
      browser.close();
      await browser.done;
    }
  }
  if (name==='waves' && process.argv.includes('--measure')) {
    // Keep the projection and the row identical. Change only the send operation.
    const control = readFileSync(base+'.ceru','utf8').replace('if !batch::submit(borrow row) { return; }',
      'for (mut k: i64 = 0; k < 140; k = k+1) { item: batch::Shape = row[k]; '+
      'print([item.op,item.a,item.b,item.c,item.d,item.e,item.f,item.color,0]); print(""); }');
    const path = join(scratch,'single.ceru');
    writeFileSync(path,control);
    const direct = build(path,'single');
    const input = 'V\n2\n1\n'+'F\n4\n'.repeat(36)+'Q\n';
    const stream = run(app,[],input);
    assert.ok(stream.equals(run(direct,[],input)));
    assert.equal(stream.toString().match(/\[100,/g).length,38);
    console.log(stream.length,createHash('sha256').update(stream).digest('hex'));
    const play = app+'.play';
    writeFileSync(play,'click 2\n'+'tick\n'.repeat(36)+'expect 60\n');
    for (const program of [direct,app]) {
      replay(program,play);
      const times = [];
      for (let i=0; i<5; i++) {
        const start = performance.now();
        replay(program,play);
        times.push(Math.round(performance.now()-start));
      }
      console.log(program,times,'median ms',times.toSorted((a,b)=>a-b)[2]);
    }
  }
}
