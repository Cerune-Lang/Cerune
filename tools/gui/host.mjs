import { spawn } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { chromium } from 'playwright-core';
import { frames, encode } from './protocol.mjs';
import { install } from './render.mjs';

const style = readFileSync(new URL('base.css', import.meta.url), 'utf8');

export async function launch({ args, executable = 'cerune', channel = 'chrome',
  css = '', headless = true, viewport = {width:1280,height:820}, observe = false }) {
  const browser = await chromium.launch({ channel, headless, args:['--disable-background-networking'] });
  let page;
  try {
    page = await browser.newPage({ viewport:headless ? viewport : null, offline:true,
      serviceWorkers:'block', acceptDownloads:false });
    await page.route('**/*', r => r.abort());
    await page.setContent(`<!doctype html><meta charset="utf-8">
      <meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
      <main aria-busy="true"></main>`);
    await page.addStyleTag({ content:style + '\n' + css });
    await page.evaluate(install);
  } catch (error) {
    await browser.close();
    throw error;
  }
  let current, index = 0, closing = false, timeout, failure;
  const history = [];
  function record(kind, target = 0) {
    const entry = Object.freeze({ frame:index, kind, target });
    if (history.length === 256) history.shift();
    history.push(entry);
    if (observe) console.error(JSON.stringify(entry));
  }
  const child = spawn(executable, args, { stdio:['pipe','pipe','inherit'], windowsHide:true });
  const exited = new Promise(resolve => {
    child.once('error', error => { failure = error; resolve(null); });
    child.once('close', code => resolve(code));
  });
  child.stdin.on('error', error => {
    if (error.code !== 'EPIPE') { failure = error; child.kill(); }
  });
  function close() {
    if (closing) return;
    closing = true;
    record('close');
    child.stdin.end('Q\n');
    timeout = setTimeout(() => child.kill(), 5000);
  }
  page.on('close', close);
  await page.exposeFunction('notify', event => {
    if (closing || !current || event.frame !== index) return;
    try {
      const input = encode(event, current);
      current = undefined;
      record(event.kind, event.target);
      child.stdin.write(input);
    } catch (error) {
      failure = error;
      close();
    }
  });
  const done = (async () => {
    try {
      for await (const frame of frames(child.stdout)) {
        if (closing) continue;
        if (current) throw new Error('Unexpected frame before input');
        current = frame;
        index++;
        record('present');
        await page.evaluate(data => window.draw(data), {frame,index});
      }
      const code = await exited;
      if (failure) throw failure;
      if (code !== 0) throw new Error('Cerune stopped (' + code + ')');
    } finally {
      closing = true;
      clearTimeout(timeout);
      if (child.exitCode === null && !child.signalCode) child.kill();
      await exited;
      record('exit');
      await browser.close();
    }
  })();
  return {page, done, close, snapshot: () => Object.freeze([...history])};
}

if (process.argv[1] && pathToFileURL(resolve(process.argv[1])).href === import.meta.url) {
  const argv = process.argv.slice(2);
  const pos = argv.indexOf('--');
  if (pos < 0 || pos + 1 === argv.length) throw new Error('host.mjs [--style FILE] [--observe] -- run FILE ...');
  const options = {args:argv.slice(pos + 1), executable:process.env.CERUNE,
    channel:process.env.CERUNE_BROWSER, headless:false};
  for (let i = 0; i < pos; i++) {
    if (argv[i] === '--observe') options.observe = true;
    else if (argv[i] === '--style' && i + 1 < pos) options.css = readFileSync(argv[++i],'utf8');
    else throw new Error('Invalid host option');
  }
  const app = await launch(options);
  await app.done;
}
