// Optional integration checks. Use only trusted local source checkouts.
import { launch } from '../../tools/gui/host.mjs';
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdtempSync, readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import assert from 'node:assert/strict';

const [workspace, elf] = process.argv.slice(2);
if (!elf) throw Error('Usage: node experiments/gui/run.mjs WORKSPACE KERNEL.ELF');
const executable = resolve(process.env.CERUNE || 'target/debug/cerune');
const read = file => readFileSync(file,'utf8');
const run = (...args) => execFileSync(executable,args,{windowsHide:true,timeout:45000,encoding:'utf8'});
const out = resolve('target/gui-preview');
mkdirSync(out,{recursive:true});
const root = mkdtempSync(join(out,'study-'));

for (const file of ['stelle/src/world.ceru','Tarot/src/cards.ceru','Nerune/src/semantic_ir.ceru']) {
  copyFileSync(join(workspace,file),join(root,file.split('/').at(-1)));
}
const layout = `
body { min-height:100vh; background-image:radial-gradient(ellipse at top right,#73caff29,transparent 70%) }
main { max-width:592px; padding:24px }
[data-part=studio] { border:1px solid #81bfff55; border-radius:24px; padding:24px; gap:18px }
[data-part=studio] > .label:first-child { font-size:23px; font-weight:bold }
svg { align-self:center }
.field input[type=range] { width:62% }
button { font-size:15px; padding:7px 15px }
`;

async function preview(name, operate, source=name) {
  const file = join(root,name+'.ceru');
  copyFileSync('experiments/gui/'+source+'.ceru',file);
  execFileSync(executable,['check',file],{windowsHide:true,timeout:30000});
  const app = await launch({headless:true,executable,css:layout,viewport:{width:580,height:680},args:['run',file]});
  const p = app.page;
  try {
    p.setDefaultTimeout(12000);
    await p.locator('svg').waitFor();
    let frame=1;
    const act = async fn=>{
      await fn();
      await p.locator('main[data-frame="'+(++frame)+'"]').waitFor();
    };
    await operate(p,act);
    assert.ok(await p.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
    await p.screenshot({path:join(out,name+'.png'),fullPage:true});
    await p.getByText('Close',{exact:true}).click();
    await app.done;
    console.log(name,app.snapshot().map(e=>e.kind).join(' '));
  } finally { app.close(); await app.done; }
}

await preview('stelle', async (p,act)=>{
  await act(()=>p.getByText('Interact',{exact:true}).click());
  await p.getByText('Lantern acquired').waitFor();
  await act(()=>p.locator('svg').press('ArrowDown'));
  assert.deepEqual(await p.locator('.number').allTextContents(),['1','2']);
});
await preview('tarot', async (p,act)=>{
  await act(()=>p.getByRole('slider').press('ArrowRight'));
  await act(()=>p.getByRole('checkbox').click());
  await p.getByText('The Magician',{exact:true}).waitFor();
  assert.match(await p.locator('main').textContent(),/道具/);
});
await preview('nerune',async (p,act)=>{
  await act(()=>p.locator('svg').click({position:{x:304,y:48}}));
  await act(()=>p.getByRole('slider').press('ArrowRight'));
  assert.equal(await p.locator('.number').textContent(),'9');
});

async function inspect(name,title,rows) {
  assert.ok(rows.length>=2 && rows.length<=60);
  const peak = Math.max(1,...rows.map(r=>r[2]));
  const entries = rows.map(([label,detail,value])=>{
    assert.ok([label,detail].every(s=>/^[ -~]+$/.test(s) && !/["\\]/.test(s)));
    assert.ok(Number.isSafeInteger(value) && value>=0);
    return 'Item { title: "' + label + '", detail: "' + detail +
      '", height: ' + (8 + Math.round(150 * value/peak)) + ' }';
  });
  writeFileSync(join(root,'series.ceru'),
    'pub type Item { title: string, detail: string, height: i64 }\n' +
    'pub const TITLE: string = "'+title+'";\n' +
    'pub const ITEMS: [Item; '+rows.length+'] = ['+entries.join(',\n')+'];\n');
  await preview(name,async (p,act)=>{
    await act(()=>p.locator('svg').press('ArrowRight'));
    await p.getByText(rows[1][0],{exact:true}).waitFor();
    await act(()=>p.getByRole('slider').press('End'));
    await p.getByText(rows.at(-1)[1],{exact:true}).first().waitFor();
  },'inspect');
}

const cpu = read(join(workspace,'Cisa/src/cpu.ceru'));
const trace = join(root,'cycles.ceru');
writeFileSync(trace,cpu.replace('cycles = cycles + 1;',
  'print("pc"); print(machine.cpu.pc); cycles = cycles + 1;'));
const line = /pc\r?\n(\d+)\r?\n/g;
const log = run('run',trace);
assert.equal(log.replace(line,''),run('run',join(workspace,'Cisa/src/cpu.ceru')));
await inspect('cisa','Cisa  /  Program counter', Array.from(log.matchAll(line),
  ([,pc],i)=>['Cycle '+(i+1),'Next PC = '+pc,Number(pc)]));

const tint = await import(pathToFileURL(resolve(workspace,'Tint-St/src/origins.ts')));
const source = 'examples/floating_point.ceru';
const asm = run('emit-asm',source,'--target','x86_64-unknown-linux-gnu','--annotate-origins');
const map = tint.buildByteToChar(read(source));
const nodes = new Map();
for (const {node,line,start,end} of tint.parseOriginAnnotations(asm)) {
  const {from,to} = tint.charRangeForBytes(map,start,end);
  if (!nodes.has(node)) nodes.set(node,['Node #'+node+' / ASM line '+(line+1),
    'Source bytes '+start+'..'+end+' / '+read(source).slice(from,to).trim().replace(/\s+/g,' '),end-start]);
}
await inspect('tint','Tint*  /  Source span length',Array.from(nodes.values()).slice(0,60));

const bytes = readFileSync(elf);
assert.equal(bytes.subarray(0,6).toString('hex'),'7f454c460201');
assert.equal(bytes.readUInt16LE(18),62);
const loads = [];
for(let i=0;i<bytes.readUInt16LE(56);i++) {
  const pos=Number(bytes.readBigUInt64LE(32))+i*bytes.readUInt16LE(54);
  if (bytes.readUInt32LE(pos)!==1) continue;
  const flags=bytes.readUInt32LE(pos+4);
  const len=Number(bytes.readBigUInt64LE(pos+40));
  const permissions=['R','W','X'].map((s,i)=>flags&(4>>i)?s:'-').join('');
  loads.push(['LOAD '+i+' / '+permissions,
    '0x'+bytes.readBigUInt64LE(pos+16).toString(16)+' / '+len+' bytes',len]);
}
await inspect('liseos','LiseOS  /  Segment sizes',loads);
