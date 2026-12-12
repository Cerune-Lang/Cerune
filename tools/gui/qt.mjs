import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { createInterface } from 'node:readline';

export async function qtDisplay({python,headless,viewport,qtStyle},notify,close,fail) {
  const file = fileURLToPath(new URL('./qt_host.py',import.meta.url));
  const child = spawn(python,['-I','-u',file,String(viewport.width),String(viewport.height),...(qtStyle ? [qtStyle] : [])],{
    windowsHide:true,stdio:['pipe','pipe','inherit'],
    env:headless ? {...process.env,QT_QPA_PLATFORM:'offscreen'} : process.env
  });
  let disposing = false;
  const exited = new Promise(resolve => child.once('close',code=>{
    resolve();
    if (!disposing && code !== 0) fail(Error('Qt host stopped (' + code + ')'));
    else if (!disposing) close();
  }));
  child.on('error',fail);
  child.stdin.on('error',error=>{ if (!disposing && error.code !== 'EPIPE') fail(error); });
  const lines = createInterface({input:child.stdout});
  lines.on('line',line=>{
    try {
      const event = JSON.parse(line);
      if (event.kind === 'close') close();
      else notify(event);
    } catch { fail(Error('Invalid Qt event')); }
  });
  return {
    draw(payload) { child.stdin.write(JSON.stringify(payload)+'\n'); },
    async dispose() {
      disposing = true;
      child.stdin.end();
      const stop = setTimeout(()=>child.kill(),3000);
      await exited;
      clearTimeout(stop);
    }
  };
}
