import { test } from 'node:test';
import assert from 'node:assert/strict';
import { frames, encode } from './protocol.mjs';
import { launch } from './host.mjs';

async function read(bytes) {
  const out = [];
  for await (const f of frames(Array.from(Buffer.from(bytes), b => Buffer.of(b)))) out.push(f);
  return out;
}

test('lengths count UTF-8 bytes, including embedded LF and NUL', async () => {
  const begin = '[100, 1, 2, 3, 0, 0, 0, 0, 5]\n空\n\0\n';
  const end = '[101, 0, 0, 0, 0, 0, 0, 0, 0]\n\n';
  const action = '[14, 1, 0, 0, 0, 0, 0, 0, 0]\n\n';
  const close = '[11, 0, 0, 0, 0, 0, 0, 0, 0]\n\n';
  const number = '[13, 9223372036854775807, 0, 0, 0, 0, 0, 0, 0]\n\n';
  const [frame] = await read(begin + action + number + close + end);
  assert.equal(frame[0][8], '空\n\0');
  assert.equal(frame[2][1], '9223372036854775807');
  assert.throws(() => encode({kind:'activate',target:2}, frame));
  assert.throws(() => encode({kind:'submit',target:1,text:'x\nQ'}, frame));
  for (const invalid of [begin, begin + close + end, begin + action + end,
    begin + (action + close).repeat(2) + end, begin + end.slice(0,-1)]) {
    await assert.rejects(read(invalid));
  }
});

test('two activations, pointer coordinates, resize and close', {timeout:45000}, async t => {
  const app = await launch({ executable:process.env.CERUNE || 'target/debug/cerune',
    args:['run','examples/gui/counter.ceru'] });
  t.after(async () => { app.close(); await app.done; });
  const p = app.page;
  p.setDefaultTimeout(10000);
  const next = p.getByRole('button', {name:'Add one'});
  await next.click();
  await p.getByText('1', {exact:true}).waitFor();
  const snapshot = app.snapshot();
  assert.throws(() => { snapshot[0].kind = 'close'; });
  await next.press('Enter');
  await p.getByText('2', {exact:true}).waitFor();
  const canvas = p.locator('svg');
  // The browser rounds the viewport click to CSS pixels. The canvas origin
  // can fall between pixels when system fonts have fractional line heights.
  await canvas.click({position:{x:20,y:30}});
  await p.locator('main[data-frame="4"]').waitFor();
  const [x,y] = await p.locator('circle').evaluate(n => [n.cx.baseVal.value, n.cy.baseVal.value]);
  assert.ok(Math.abs(x - 20) <= 1 && Math.abs(y - 30) <= 1);
  await p.setViewportSize({width:390,height:740});
  await p.locator('main[data-frame="5"]').waitFor();
  await p.getByText('Close', {exact:true}).click();
  await app.done;
  assert.deepEqual(app.snapshot().map(e => e.kind), [
    'present','activate','present','activate','present','pointer','present','resize','present','activate','exit'
  ]);
  assert.equal(snapshot.length, 3);
});
