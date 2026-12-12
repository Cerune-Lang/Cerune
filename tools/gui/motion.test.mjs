import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { launch } from './host.mjs';
import { encode, frames } from './protocol.mjs';
import { setting } from './settings.mjs';

const executable = process.env.CERUNE || 'target/debug/cerune';
const file = 'examples/gui/orbit.ceru';
const python = process.env.CERUNE_PYTHON;

function directory(t) {
  const path = mkdtempSync(join(tmpdir(),'gui-store-'));
  t.after(()=>rmSync(path,{recursive:true,force:true}));
  return join(path,'prefs.json');
}

test('bounded setting values, missing store and unrelated file', t=>{
  const path = directory(t);
  const request = [19,2,30,0,0,0,0,0,'test.delay'];
  assert.equal(setting(undefined,request),'S\n2\n30\n2\n');
  assert.equal(setting(path,request),'S\n2\n30\n1\n');
  request[3] = 1;
  writeFileSync(path,'{}');
  assert.equal(setting(path,request),'S\n2\n30\n3\n');
  assert.equal(readFileSync(path,'utf8'),'{}');
  assert.throws(()=>encode({kind:'change',target:3,x:11},[[17,3,0,10]]));
  assert.throws(()=>encode({kind:'key',target:2,x:1},[[20,2,40,40,0]]));
});

test('scripted motion, directional keys and widgets agree across executors',async ()=>{
  let reference;
  for (const [route,...flags] of [['run'],['run-mir'],['run-mir','--ssa'],['run-vm']]) {
    const bytes = execFileSync(executable,[route,file,...flags],{windowsHide:true,
      input:'S\n9\n220\n1\nF\n6\nK\n1\n1\nV\n3\n200\nV\n2\n1\nQ\n'});
    if (reference) assert.ok(reference.equals(bytes));
    reference = bytes;
  }
  const views = [];
  for await (const frame of frames([reference])) views.push(frame);
  assert.equal(views.length,6);
  assert.deepEqual(views.map(f=>f.some(x=>x[0]===18)),[false,true,true,false,false,true]);
  assert.equal(views[4].find(x=>x[0]===17)[2],200);
  if (python) execFileSync(python,['-B','tools/gui/test_qt.py'],
    {input:JSON.stringify(views[1]),windowsHide:true,timeout:25000});
});

test('animation ends after four ticks on each display', {timeout:45000}, async t=>{
  for (const backend of python ? ['qt','browser'] : ['browser']) {
    const app = await launch({backend,executable,args:['run',file,'--','preview']});
    t.after(app.close);
    await app.done;
    assert.equal(app.snapshot().filter(e=>e.kind==='tick').length,4);
    assert.equal(app.snapshot().at(-1).kind,'exit');
  }
});

test('pause, step, save and reopen without exposing preferences in the trace', {timeout:45000},async t=>{
  const settings = directory(t);
  const start = async ()=>{
    const app = await launch({executable,settings,args:['run',file]});
    t.after(async()=>{ app.close(); await app.done; });
    app.page.setDefaultTimeout(10000);
    return app;
  };
  const a = await start();
  const p = a.page;
  await p.locator('svg').press('ArrowLeft');
  await p.locator('input[type=checkbox]:not(:checked)').waitFor();
  await p.getByRole('slider').press('ArrowRight');
  await p.getByText('221',{exact:true}).waitFor();
  await p.getByText('Save interval').click();
  await p.getByText('Saved.').waitFor();
  assert.equal(JSON.parse(readFileSync(settings)).values['orbit.delay'],221);
  assert.ok(!JSON.stringify(a.snapshot()).includes('orbit.delay'));
  await p.close();
  await a.done;
  const b = await start();
  await b.page.getByText('221',{exact:true}).waitFor();
  await b.page.getByText('Close',{exact:true}).click();
  await b.done;
});
