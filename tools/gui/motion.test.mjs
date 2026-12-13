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

});

test('Koi wraps the frame counter, moves the ripples and runs on a timer', {timeout:60000}, async t=>{
  const app = await launch({executable,args:['run','examples/gallery/koi.ceru']});
  t.after(async()=>{ app.close(); await app.done; });
  const p = app.page;
  p.setDefaultTimeout(20000);
  const water = p.locator('svg');
  await water.press('ArrowLeft');
  await p.getByText('71',{exact:true}).waitFor();
  await p.getByText('Step',{exact:true}).click();
  await p.getByText('0',{exact:true}).waitFor();
  // Both inputs occur in the same turn so the pond cannot redraw between them.
  await water.evaluate(svg=>{
    const box = svg.getBoundingClientRect();
    svg.dispatchEvent(new MouseEvent('click',{clientX:box.x+87,clientY:box.y+52,bubbles:true}));
    document.querySelector('input[type=checkbox]').click();
  });
  await p.getByText('2',{exact:true}).waitFor();
  const events = app.snapshot().map(e=>e.kind).filter(k=>['pointer','change','tick'].includes(k));
  assert.deepEqual(events.slice(0,4),['pointer','change','tick','tick']);
});

test('animation ends after four ticks in the browser', {timeout:45000}, async t=>{
  const app = await launch({executable,args:['run',file,'--','preview']});
  t.after(app.close);
  await app.done;
  assert.equal(app.snapshot().filter(e=>e.kind==='tick').length,4);
  assert.equal(app.snapshot().at(-1).kind,'exit');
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

test('the same drawing commands reach each presenter', async () => {
  for (const [source,input,checks] of [
    ['cube','V\n2\n1\nF\n6\nK\n1\n3\nV\n3\n0\nQ\n',[12,12,12,12,0]],
    ['ink','D\n1\n120\n50\nM\n1\n140\n60\nU\n1\n160\n90\nV\n2\n0\nQ\n',[0,12,24,36,3]]
  ]) {
    let reference;
    for (const [route,...flags] of [['run'],['run-mir'],['run-mir','--ssa'],['run-vm']]) {
      const bytes = execFileSync(executable,[route,'examples/gui/'+source+'.ceru',...flags],
        {windowsHide:true,input,timeout:30000});
      if (reference) assert.ok(reference.equals(bytes),source+' '+route);
      reference = bytes;
    }
    const counts = [];
    for await (const frame of frames([reference]))
      counts.push(frame.filter(row=>row[0]===(source==='cube'?24:22)).length);
    assert.deepEqual(counts,checks);
  }
});

test('sketch keeps the release when drag samples outpace redraw', {timeout:45000}, async t=>{
  const app = await launch({executable,args:['run','examples/gui/ink.ceru'],headless:true});
  t.after(async()=>{app.close();await app.done;});
  const page = app.page;
  page.setDefaultTimeout(10000);
  const canvas = page.locator('svg');
  const {x,y} = await canvas.boundingBox();
  await page.mouse.move(x+30,y+50);
  await page.mouse.down();
  await page.mouse.move(x+95,y+50,{steps:6});
  await page.mouse.up();
  const deadline = Date.now()+15000;
  while (!app.snapshot().some(e=>e.kind==='release') && Date.now()<deadline)
    await new Promise(resolve=>setTimeout(resolve,20));
  const release = app.snapshot().find(e=>e.kind==='release');
  assert.ok(release);
  await page.locator('main[data-frame="'+(release.frame+1)+'"]').waitFor();
  assert.ok(await page.locator('circle').count() >= 36);
  const events=app.snapshot().map(e=>e.kind).filter(k=>k!=='present');
  assert.equal(events[0],'press');
  assert.ok(events.includes('drag'));
  assert.equal(events.at(-1),'release');
  const before = await page.locator('circle').count();
  const clear = page.getByRole('button',{name:'Clear',exact:true});
  await clear.click();
  const keep = page.getByRole('button',{name:'Keep drawing'});
  await keep.waitFor();
  assert.equal(await page.getByRole('slider').count(),0);
  assert.equal(await page.getByRole('button').count(),2);
  // Submit one confirmation button while the host is waiting for a resized frame.
  await page.evaluate(()=>{
    const notify=window.notify;
    window.notify=event=>{
      if (event.kind==='resize') {
        window.notify=notify;
        document.querySelector('button[data-id="5"]').click();
      }
      return notify(event);
    };
  });
  await page.setViewportSize({width:375,height:670});
  await clear.waitFor();
  assert.deepEqual(app.snapshot().slice(-4).map(e=>e.kind),['resize','present','activate','present']);
  assert.equal(await page.locator('circle').count(),before);
  await clear.click();
  await page.getByRole('button',{name:'Clear all',exact:true}).click();
  await page.locator('.number',{hasText:'0'}).waitFor();
  assert.equal(await page.locator('circle').count(),0);
  assert.throws(()=>encode({kind:'drag',target:1,x:1,y:1},[[20,1,2,2,1]]));
});

test('studio keeps selection during resize, saves its theme and omits text from observation', {timeout:60000},async t=>{
  const settings = directory(t);
  async function studio(){
    const app = await launch({executable,settings,observe:true,args:['run','examples/gallery/studio.ceru']});
    t.after(app.close);
    app.page.setDefaultTimeout(15000);
    return app;
  }
  const app = await studio();
  const p = app.page;
  const input = p.getByRole('searchbox');
  await input.fill('Sea🌊');
  await input.evaluate(n=>n.setSelectionRange(1,3));
  await p.setViewportSize({width:340,height:480});
  await p.locator('main[data-frame="3"]').waitFor();
  assert.deepEqual(await input.evaluate(n=>[n.selectionStart,n.selectionEnd]),[1,3]);
  await input.press('Enter');
  await p.getByText('Caption updated').waitFor();
  await p.getByText('Night',{exact:true}).click();
  await p.getByText('Preview').waitFor();
  await p.getByText('Save theme').click();
  await p.getByText('Saved').waitFor();
  assert.ok(app.snapshot().some(e=>e.commands>10));
  assert.ok(!JSON.stringify(app.snapshot()).includes('Sea'));
  await p.getByText('Close',{exact:true}).click();
  await app.done;
  const next = await studio();
  await next.page.getByRole('button',{name:'Night',pressed:true}).waitFor();
  await next.page.getByText('Restored Night',{exact:true}).waitFor();
  await next.page.getByText('Close',{exact:true}).click();
  await next.done;
});

test('composition retains the field until resize, then resumes the timer in order', {timeout:60000},async t=>{
  const source = directory(t)+'.ceru';
  writeFileSync(source,`import "std:gui" as ui;
    fn main() -> void {
        mut running: bool = false;
        while true {
            ui::begin("Compose", 16777215, 0, 255);
            ui::input(1,"Caption");
            ui::button(2,"Start");
            if running { ui::after(3, 500); }
            ui::present();
            e: ui::Event = ui::next_event();
            if e.kind == ui::CLOSE || e.kind == ui::INVALID { return; }
            if e.kind == ui::ACTIVATE { running = true; }
            if e.kind == ui::TICK { running = false; }
        }
    }`);
  for (const observe of [false,true]) {
    const app=await launch({executable,observe,args:['run',source]});
    const p=app.page;
    p.setDefaultTimeout(8000);
    try {
      await p.locator('main[data-frame="1"]').waitFor();
      await p.clock.install({time:new Date('2026-01-01T00:00:00Z')});
      await p.clock.pauseAt(new Date('2026-01-01T00:01:00Z'));
      await p.getByRole('button',{name:'Start'}).click();
      await p.locator('main[data-frame="2"]').waitFor();
      const field=p.getByRole('searchbox');
      await field.fill('月🌙光');
      await field.evaluate(n=>{
        n.setSelectionRange(1,3,'backward');
        n.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}));
        n.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true}));
      });
      await p.setViewportSize({width:550,height:420});
      // Drive the viewport notification before advancing the page's virtual clock.
      await p.evaluate(()=>window.dispatchEvent(new Event('resize')));
      await p.clock.runFor(1100);
      const sequence=()=>app.snapshot().map(e=>e.kind);
      assert.deepEqual(sequence(),['present','activate','present']);
      await field.evaluate(n=>n.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true})));
      await p.clock.runFor(50);
      await p.locator('main[data-frame="3"]').waitFor();
      await p.clock.runFor(550);
      await p.locator('main[data-frame="4"]').waitFor();
      assert.deepEqual(sequence(),['present','activate','present','resize','present','tick','present']);
      assert.deepEqual(await field.evaluate(n=>[document.activeElement===n,n.value,n.selectionStart,
        n.selectionEnd,n.selectionDirection]),[true,'月🌙光',1,3,'backward']);
      assert.ok(!JSON.stringify(app.snapshot()).includes('月'));
    } finally {
      app.close();
      await app.done;
    }
  }
});

test('Studio reports an unreadable store and failed saves, then remains usable', {timeout:45000}, async t=>{
  for (const corrupt of [true,false]) {
    const file = directory(t);
    const settings = corrupt ? file : join(file,'missing','prefs.json');
    if (corrupt) writeFileSync(file,'{}');
    const app = await launch({executable,settings,observe:true,args:['run','examples/gallery/studio.ceru']});
    t.after(app.close);
    const p = app.page;
    p.setDefaultTimeout(10000);
    if (corrupt) await p.getByText('Cannot read settings. Using Day.',{exact:true}).waitFor();
    await p.getByText('Night',{exact:true}).click();
    await p.getByText('Preview',{exact:true}).waitFor();
    await p.getByText('Save theme',{exact:true}).click();
    await p.getByText('Check the settings path.',{exact:true}).waitFor();
    await p.getByText('Day',{exact:true}).click();
    await p.getByText('Preview',{exact:true}).waitFor();
    await p.getByText('Close',{exact:true}).click();
    await app.done;
    assert.doesNotMatch(JSON.stringify(app.snapshot()),/studio\.night|prefs\.json/);
    if (corrupt) assert.equal(readFileSync(file,'utf8'),'{}');
    else assert.throws(()=>readFileSync(file),{code:'ENOENT'});
  }
});

test('paste validates the full UTF-8 edit without reading the system clipboard', {timeout:45000},async t=>{
  const app = await launch({executable,args:['run','examples/gallery/studio.ceru']});
  t.after(app.close);
  const input = app.page.getByRole('searchbox');
  await input.fill('月🌙光');
  await input.evaluate(n=>n.setSelectionRange(1,3,'backward'));
  const accepted = text=>input.evaluate((n,text)=>{
    const clipboardData = new DataTransfer();
    clipboardData.setData('text/plain',text);
    return n.dispatchEvent(new ClipboardEvent('paste',{clipboardData,cancelable:true,bubbles:true}));
  },text);
  for (const rejected of ['x\ny','x\ry','x\u0000y','x\ty','a'.repeat(4091)]) {
    assert.equal(await accepted(rejected),false);
  }
  assert.deepEqual(await input.evaluate(n=>[n.value,n.selectionStart,n.selectionEnd,n.selectionDirection]),
    ['月🌙光',1,3,'backward']);
  assert.equal(await accepted('a'.repeat(4090)),true);
  assert.equal(await accepted('星'),true);
  // Synthetic paste has no default action. Insert only into this isolated page.
  await app.page.keyboard.insertText('星');
  await input.press('Enter');
  await app.page.getByText('月星光',{exact:true}).waitFor({timeout:10000});
  assert.ok(!JSON.stringify(app.snapshot()).includes('星'));
  await app.page.getByText('Close',{exact:true}).click();
  await app.done;
});

test('a queued click expires if resize replaces the button label', {timeout:30000}, async t=>{
  const source = directory(t)+'.ceru';
  writeFileSync(source,`import "std:gui" as ui;
    fn main() -> void {
        ui::begin("Resize",16777215,0,255);
        ui::button(1,"Keep");
        ui::present();
        first: ui::Event = ui::next_event();
        ui::begin("Resize",16777215,0,255);
        ui::button(1,"Remove");
        ui::present();
        second: ui::Event = ui::next_event();
    }`);
  const app=await launch({executable,args:['run',source]});
  t.after(async()=>{app.close();await app.done;});
  await app.page.getByText('Keep').waitFor({timeout:8000});
  await app.page.evaluate(()=>{
    const notify=window.notify;
    window.notify=event=>{
      if(event.kind==='resize') document.querySelector('button').click();
      return notify(event);
    };
  });
  await app.page.setViewportSize({width:500,height:400});
  await app.page.getByText('Remove').waitFor({timeout:8000});
  assert.deepEqual(await app.page.locator('main').getAttribute('aria-busy'),'false');
  assert.deepEqual(app.snapshot().map(e=>e.kind),['present','resize','present']);
});

test('Orbit saves the new interval when the slider and Save arrive during resize', {timeout:30000},async t=>{
  const settings = directory(t);
  const app = await launch({executable,settings,args:['run',file]});
  t.after(async()=>{app.close();await app.done;});
  const p = app.page;
  await p.getByRole('slider').waitFor();
  await p.evaluate(()=>{
    const notify = window.notify;
    window.notify = event=>{
      if (event.kind==='resize') {
        const slider = document.querySelector('input[type=range]');
        slider.value = '305';
        slider.dispatchEvent(new Event('change',{bubbles:true}));
        document.querySelector('button[data-id="4"]').click();
      }
      return notify(event);
    };
  });
  await p.setViewportSize({width:550,height:420});
  await p.getByText('321',{exact:true}).waitFor({timeout:8000});
  await p.getByText('Saved.',{exact:true}).waitFor({timeout:8000});
  const kinds = app.snapshot().map(e=>e.kind).filter(k=>['resize','change','activate','save'].includes(k));
  assert.deepEqual(kinds,['resize','change','activate','save']);
  assert.equal(JSON.parse(readFileSync(settings)).values['orbit.delay'],321);
});

test('Lens changes before release, survives resize, and stops on cancel or blur', {timeout:45000},async t=>{
  const app = await launch({executable,args:['run','examples/gui/cube.ceru']});
  t.after(async()=>{ app.close(); await app.done; });
  const p = app.page;
  p.setDefaultTimeout(8000);
  const slider = p.getByRole('slider');
  const lens = n => p.getByText(String(n),{exact:true}).waitFor();
  await lens(360);
  const box = await slider.boundingBox();
  const y = box.y + box.height/2;
  await p.mouse.move(box.x+20,y);
  await p.mouse.down();
  await p.mouse.move(box.x,y);
  await lens(140);
  await p.setViewportSize({width:940,height:770});
  await p.waitForFunction(()=>document.querySelector('main').dataset.frame >= 3);
  await p.mouse.move(930,5);
  await lens(440);
  await p.mouse.up();
  await slider.press('ArrowLeft');
  await lens(439);
  for (const mode of ['pointercancel','blur']) {
    const b = await slider.boundingBox();
    await p.mouse.move(b.x+20,b.y+6);
    await p.mouse.down();
    await p.mouse.move(b.x,b.y+6);
    await lens(140);
    await p.evaluate(mode=>{
      if (mode==='blur') window.dispatchEvent(new Event(mode));
      else document.querySelector('main').dispatchEvent(new PointerEvent(mode,{pointerId:1,bubbles:true}));
    },mode);
    await p.mouse.move(930,5);
    await p.mouse.up();
    await slider.press('ArrowRight');
    await lens(141);
  }
  assert.deepEqual(app.snapshot().filter(e=>e.kind==='change').map(e=>e.target), Array(7).fill(5));
});

test('a primary touch updates Lens and cancellation keeps the last value', {timeout:30000},async t=>{
  const app = await launch({executable,args:['run','examples/gui/cube.ceru']});
  t.after(async()=>{ app.close(); await app.done; });
  const p = app.page;
  p.setDefaultTimeout(8000);
  const session = await p.context().newCDPSession(p);
  await session.send('Emulation.setTouchEmulationEnabled',{enabled:true});
  const box = await p.getByRole('slider').boundingBox();
  const touch = (type,x) => session.send('Input.dispatchTouchEvent',{
    type, touchPoints:x===undefined ? [] : [{x,y:box.y+box.height/2}]
  });
  await touch('touchStart',box.x+32);
  await touch('touchMove',box.x+box.width);
  await p.getByText('440',{exact:true}).waitFor();
  await touch('touchCancel');
  await p.getByRole('slider').press('ArrowLeft');
  await p.getByText('439',{exact:true}).waitFor();
});

test('a new slider with the same ID cannot inherit a held pointer', {timeout:30000},async t=>{
  const source = directory(t)+'.ceru';
  writeFileSync(source,`import "std:gui" as ui;
    fn main() -> void {
        ui::begin("Replace",16777215,0,255);
        ui::slider(1,"Lens",20,100);
        ui::present();
        first: ui::Event = ui::next_event();
        ui::begin("Replace",16777215,0,255);
        ui::slider(1,"Exposure",10,100);
        ui::present();
        second: ui::Event = ui::next_event();
    }`);
  const app = await launch({executable,args:['run',source]});
  t.after(async()=>{app.close();await app.done;});
  const p = app.page;
  p.setDefaultTimeout(8000);
  const b = await p.getByRole('slider',{name:'Lens'}).boundingBox();
  await p.mouse.move(b.x+20,b.y+8);
  await p.mouse.down();
  await p.mouse.move(b.x,b.y+8);
  await p.getByRole('slider',{name:'Exposure'}).waitFor();
  await p.mouse.move(b.x+b.width,b.y+8);
  await p.mouse.up();
  assert.equal(await p.locator('main').getAttribute('aria-busy'),'false');
  assert.deepEqual(app.snapshot().map(e=>e.kind),['present','change','present']);
});

test('dragging text keeps the active field until release and then delivers resize', {timeout:30000}, async t=>{
  const app=await launch({executable,args:['run','examples/gallery/studio.ceru']});
  t.after(async()=>{app.close();await app.done;});
  const p = app.page;
  p.setDefaultTimeout(8000);
  const field = p.getByRole('searchbox');
  await field.fill('月🌙光');
  await field.evaluate(n=>{window.initialField = n;});
  const b = await field.boundingBox();
  await p.mouse.move(b.x+3,b.y+b.height/2);
  await p.mouse.down();
  await p.mouse.move(b.x+105,b.y+b.height/2,{steps:5});
  await p.setViewportSize({width:960,height:720});
  await p.evaluate(()=>new Promise(resolve=>setTimeout(resolve,160)));
  assert.ok(await field.evaluate(n=>n===window.initialField));
  await p.mouse.up();
  await p.waitForFunction(()=>window.initialField.isConnected===false);
  assert.deepEqual(await field.evaluate(n=>[n.selectionStart,n.selectionEnd]),[0,4]);
  await p.keyboard.insertText('曇');
  await field.press('Enter');
  await p.getByText('曇',{exact:true}).waitFor();
  assert.ok(!JSON.stringify(app.snapshot()).includes('曇'));
});

test('a slider holds the next tick until release', {timeout:30000},async t=>{
  const app=await launch({executable,args:['run','examples/gui/cube.ceru']});
  t.after(async()=>{app.close();await app.done;});
  const p=app.page;
  p.setDefaultTimeout(8000);
  await p.getByText('Rotate',{exact:true}).click();
  await p.locator('input[type=checkbox]:checked').first().waitFor();
  const b = await p.getByRole('slider').boundingBox();
  await p.mouse.move(b.x+60,b.y+b.height/2);
  await p.mouse.down();
  await p.mouse.move(b.x,b.y+b.height/2);
  await p.getByText('140',{exact:true}).waitFor();
  const count = () => app.snapshot().filter(e=>e.kind==='tick').length;
  const before = count();
  await p.evaluate(()=>new Promise(resolve=>setTimeout(resolve,150)));
  assert.equal(count(),before);
  await p.mouse.up();
  const limit = Date.now()+5000;
  while (count() === before && Date.now()<limit) await new Promise(resolve=>setTimeout(resolve,20));
  assert.ok(count()>before);
});

test('Halo recomputes the same scene after rewinding and seeking', {timeout:60000},async ()=>{
  const input = 'V\n5\n34\nV\n2\n1\nF\n6\nF\n6\nV\n2\n0\nA\n4\nV\n5\n36\nQ\n';
  let reference;
  for (const [route,...flags] of [['run'],['run-mir'],['run-mir','--ssa'],['run-vm']]) {
    const stream = execFileSync(executable,[route,'examples/gallery/halo.ceru',...flags],{input,windowsHide:true});
    if (reference) assert.ok(stream.equals(reference));
    else reference = stream;
  }
  const views = [];
  for await (const frame of frames([reference])) views.push(frame);
  assert.equal(views.length,8);
  assert.equal(views[5].find(row=>row[0]===17)[2],36);
  assert.deepEqual(views[6],views[0]);
  assert.deepEqual(views[7],views[5]);
});

test('cancellation names a delivered press even if its ID was replaced', {timeout:45000}, async t=>{
  assert.throws(()=>encode({kind:'cancel',target:1,x:2},[]));
  assert.throws(()=>encode({kind:'cancel',target:1,x:7},[],1));
  const source = directory(t)+'.ceru';
  writeFileSync(source,`import "std:gui" as ui;
    import "std:draw" as d;
    fn main() -> void {
        mut name: string = "Preview";
        mut code: i64 = 0;
        while true {
            d::begin("Cancel",16777215,0,255);
            d::drag_canvas(7,300,120,name);
            d::end();
            ui::number(code);
            d::present();
            e: ui::Event = ui::next_event();
            if e.kind == ui::CLOSE || e.kind == ui::INVALID { return; }
            if e.kind == ui::PRESS && e.x > 150 { name = "Replacement"; }
            if e.kind == ui::CANCEL { code = e.x; }
            if e.kind == ui::RELEASE { code = 99; }
        }
    }`);
  const app=await launch({executable,args:['run',source]});
  t.after(async()=>{app.close(); await app.done;});
  const p=app.page;
  p.setDefaultTimeout(8000);
  const b=await p.locator('svg').boundingBox();
  for (const reason of [1,2,3,5,6,4]) {
    await p.mouse.move(b.x+(reason===4?200:50),b.y+32);
    await p.mouse.down();
    if (reason===1) await p.keyboard.press('Escape');
    if (reason===2) await p.mouse.move(b.x+80,b.y+44);
    if (reason===2) await p.evaluate(()=>document.querySelector('main').releasePointerCapture(1));
    if (reason===2 || reason===5) await p.mouse.move(b.x+340,b.y+60);
    if (reason===3) await p.evaluate(()=>window.dispatchEvent(new Event('blur')));
    if (reason===6) await p.keyboard.press('Tab');
    if (reason===5) await p.mouse.up();
    await p.getByText(String(reason),{exact:true}).waitFor();
    if (reason!==5) await p.mouse.up();
  }
  const events=app.snapshot();
  assert.deepEqual(events.filter(e=>e.kind==='cancel').map(e=>[e.target,e.reason]),
    [1,2,3,5,6,4].map(reason=>[7,reason]));
  assert.ok(!events.some(e=>e.kind==='release'));
});

test('Cut swaps once, selects backwards, and restores the saved span on Escape', {timeout:60000},async t=>{
  const app=await launch({executable,args:['run','examples/gallery/cut.ceru']});
  t.after(async()=>{app.close();await app.done;});
  const p=app.page;
  p.setDefaultTimeout(10000);
  const svg=p.locator('svg');
  const box=await svg.boundingBox();
  const move=(x,y)=>p.mouse.move(box.x+x*box.width/640,box.y+y*box.height/294);
  const numbers=()=>p.locator('.number').allTextContents();
  const slots=()=>svg.locator('text').allTextContents();
  await move(50,60); await p.mouse.down(); await move(270,60); await p.mouse.up();
  await p.getByText('Cards swapped').waitFor();
  assert.deepEqual(await slots(),['Flower','Moon','Crystal','Loop range']);
  await move(607,225); await p.mouse.down(); await move(32,225); await p.mouse.up();
  await p.getByText('Loop updated').waitFor();
  assert.deepEqual(await numbers(),['0','71','0']);
  await move(194,225); await p.mouse.down(); await move(176,225);
  await p.getByText('18',{exact:true}).waitFor();
  assert.deepEqual(await numbers(),['18','20','0']);
  await p.mouse.up();
  await p.getByText('Loop updated').waitFor();
  assert.deepEqual(await numbers(),['18','20','18']);
  await move(40,225); await p.mouse.down(); await move(600,225);
  await p.getByText('Selecting frames').waitFor();
  await p.keyboard.press('Escape'); await p.mouse.up();
  await p.getByText('Cancelled with Escape').waitFor();
  assert.deepEqual(await numbers(),['18','20','18']);
  assert.deepEqual(await slots(),['Flower','Moon','Crystal','Loop range']);
});
