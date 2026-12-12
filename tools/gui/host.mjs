import { spawn } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { setting } from './settings.mjs';
import { qtDisplay } from './qt.mjs';
import { frames, encode } from './protocol.mjs';
import { install } from './render.mjs';

const style = readFileSync(new URL('base.css', import.meta.url), 'utf8');

async function browserDisplay({channel, headless, viewport, css}, notify, close) {
  const {chromium} = await import('playwright-core');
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
    page.on('close',close);
    await page.exposeFunction('notify',notify);
    return {page, draw: payload => page.evaluate(data => window.draw(data),payload),
      dispose: () => browser.close()};
  } catch (error) {
    await browser.close();
    throw error;
  }
}

export async function launch({ args, executable = 'cerune', channel = 'chrome', backend = 'browser',
  python = process.env.CERUNE_PYTHON || 'python', settings, qtStyle,
  css = '', headless = true, viewport = {width:1280,height:820}, observe = false }) {
  if (backend !== 'qt' && backend !== 'browser') throw Error('Unknown backend');
  if (backend === 'qt' && css) throw Error('--style requires the browser backend');
  if (backend !== 'qt' && qtStyle) throw Error('--qt-style requires the Qt backend');
  let current, index = 0, closing = false, timeout, failure;
  const history = [];
  function record(kind, target = 0) {
    const entry = Object.freeze({ frame:index, kind, target });
    if (history.length === 256) history.shift();
    history.push(entry);
    if (observe) console.error(JSON.stringify(entry));
  }
  const child = spawn(executable, args, { stdio:['pipe','pipe','inherit'], windowsHide:true });
  // Begin reading before display startup so a short-lived program cannot lose its frame.
  const stream = frames(child.stdout);
  const first = stream.next();
  first.catch(() => child.kill());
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
  function notify(event) {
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
  }
  const open = backend === 'qt' ? qtDisplay : browserDisplay;
  let display;
  try {
    display = await open({python,channel,headless,viewport,css,qtStyle},notify,close,
      error => { failure = error; close(); });
  } catch (error) {
    child.kill();
    await stream.return();
    await exited;
    throw error;
  }
  const done = (async () => {
    try {
      for (let result = await first; !result.done; result = await stream.next()) {
        const frame = result.value;
        if (closing) continue;
        if (current) throw new Error('Unexpected frame before input');
        index++;
        if (frame[1][0] === 19) {
          const request = frame[1];
          record(request[3] ? 'save' : 'load',request[1]);
          child.stdin.write(setting(settings,request));
          continue;
        }
        current = frame;
        record('present');
        await display.draw({frame,index});
      }
      const code = await exited;
      if (failure) throw failure;
      if (code !== 0) throw new Error('Cerune stopped (' + code + ')');
    } finally {
      closing = true;
      clearTimeout(timeout);
      if (child.exitCode === null && !child.signalCode) child.kill();
      await stream.return();
      await exited;
      record('exit');
      await display.dispose();
    }
  })();
  return {page:display.page, done, close, snapshot: () => Object.freeze([...history])};
}

if (process.argv[1] && pathToFileURL(resolve(process.argv[1])).href === import.meta.url) {
  const argv = process.argv.slice(2);
  const pos = argv.indexOf('--');
  if (pos < 0 || pos + 1 === argv.length) throw new Error('host.mjs [--backend browser|qt] [--settings FILE] [--style FILE|--qt-style FILE] [--observe] -- run FILE ...');
  const options = {args:argv.slice(pos + 1), executable:process.env.CERUNE,
    channel:process.env.CERUNE_BROWSER, headless:false};
  for (let i = 0; i < pos; i++) {
    if (argv[i] === '--observe') options.observe = true;
    else if (argv[i] === '--backend' && i + 1 < pos) options.backend = argv[++i];
    else if (argv[i] === '--settings' && i + 1 < pos) options.settings = resolve(argv[++i]);
    else if (argv[i] === '--qt-style' && i + 1 < pos) options.qtStyle = resolve(argv[++i]);
    else if (argv[i] === '--style' && i + 1 < pos) options.css = readFileSync(argv[++i],'utf8');
    else throw new Error('Invalid host option');
  }
  const app = await launch(options);
  await app.done;
}
