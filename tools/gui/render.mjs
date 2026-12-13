// Runs in the isolated page. Only data from a validated frame reaches this function.
export function install() {
  const root = document.querySelector('main');
  const rgb = n => '#' + n.toString(16).padStart(6, '0');
  const svg = (name, attrs) => {
    const node = document.createElementNS('http://www.w3.org/2000/svg', name);
    for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, value);
    return node;
  };
  let animation, pendingSize, timer, width = innerWidth, height = innerHeight;
  let held = false, composing = false, resizing = false;
  root.addEventListener('compositionstart', () => { composing = true; });
  function finishComposition() {
    if (!composing) return;
    composing = false;
    resize();
  }
  root.addEventListener('compositionend', finishComposition);
  root.addEventListener('focusout', finishComposition);
  root.addEventListener('pointerdown', () => { held = true; });
  for (const name of ['pointerup','pointercancel','blur'])
    window.addEventListener(name, () => { held = false; });
  function send(event) {
    if (root.ariaBusy === 'true') return;
    clearTimeout(animation);
    root.ariaBusy = 'true';
    window.notify({ ...event, frame: Number(root.dataset.frame) });
  }
  // The root survives draw(). Capture here so a refreshed SVG cannot lose pointerup.
  let pen;
  let queue = [];
  // Check against each new frame. A reused ID can now mean something else.
  function stillPresent({kind,target,label,type,x}) {
    if (kind === 'activate')
      return root.querySelector('button[data-id="'+target+'"]')?.textContent === label;
    if (kind === 'change') {
      const control = root.querySelector('input[data-id="'+target+'"]');
      return control?.type === type && control.getAttribute('aria-label') === label &&
        (type === 'checkbox' || x <= Number(control.max));
    }
    return !!root.querySelector('svg[data-pen][data-id="'+target+'"]');
  }
  function deliver() {
    if (root.ariaBusy === 'true') return;
    queue = queue.filter(stillPresent);
    if (!queue.length) return;
    const {label, type, ...event} = queue.shift();
    send(event);
  }
  function sample(e, kind) {
    if (!pen || e.pointerId !== pen.pointer) return;
    const { target, width, height, matrix } = pen;
    const p = new DOMPoint(e.clientX,e.clientY).matrixTransform(matrix);
    const clamp = (n, limit) => Math.min(limit-1,Math.max(0,Math.floor(n)));
    const ev = {kind,target,x:clamp(p.x,width),y:clamp(p.y,height)};
    if (kind === 'drag' && queue.at(-1)?.kind === 'drag') queue.pop();
    queue.push(ev);
    if (kind === 'release') pen = undefined;
    deliver();
  }
  root.onpointermove = e => sample(e,'drag');
  root.onpointerup = root.onpointercancel = e => sample(e,'release');
  function resize() {
    if (composing || !pendingSize || root.ariaBusy === 'true') return;
    pendingSize = false;
    resizing = true;
    send({ kind:'resize', x:innerWidth, y:innerHeight });
  }
  window.addEventListener('resize', () => {
    if (width === innerWidth && height === innerHeight) return;
    width = innerWidth;
    height = innerHeight;
    clearTimeout(timer);
    timer = setTimeout(() => { pendingSize = true; resize(); }, 100);
  });
  window.draw = ({ frame, index }) => {
    clearTimeout(animation);
    let alpha = 1;
    const focus = document.activeElement?.dataset.id;
    const fields = new Map([...root.querySelectorAll('input[type=search]')].map(n => [n.dataset.id, n]));
    const scroll = new Map([...root.querySelectorAll('[data-part]')].filter(n => n.scrollTop)
      .map(n => [n.dataset.part, n.scrollTop]));
    const tree = document.createDocumentFragment();
    const stack = [tree];
    for (const [op,a,b,c,d,e,f,color,text] of frame) {
      const parent = stack.at(-1);
      let node;
      if (op === 100) {
        document.title = text;
        document.body.style.setProperty('--paper', rgb(a));
        document.body.style.setProperty('--ink', rgb(b));
        document.body.style.setProperty('--accent', rgb(c));
        continue;
      }
      if (op === 101) break;
      if (op === 11) { stack.pop(); continue; }
      if (op === 10) {
        node = document.createElement('span');
        node.dataset.part = text;
        node.className = a ? 'row' : 'column';
      } else if (op === 12 || op === 13) {
        node = document.createElement('span');
        node.className = op === 12 ? 'label' : 'number';
        node.textContent = op === 12 ? text : a;
      } else if (op === 14) {
        node = document.createElement('button');
        node.dataset.id = a;
        if (b !== 2) node.setAttribute('aria-pressed', String(b === 1));
        node.onclick = () => {
          if (!resizing) return send({kind:'activate', target:a});
          if (!queue.some(e=>e.kind==='activate'))
            queue.push({kind:'activate', target:a, label:node.textContent});
        };
      } else if (op === 15) {
        node = document.createElement('input');
        node.type = 'search';
        node.dataset.id = a;
        node.setAttribute('aria-label', text);
        node.placeholder = text;
        const old = fields.get(String(a));
        if (old) {
          node.value = old.value;
          node.setSelectionRange(old.selectionStart, old.selectionEnd, old.selectionDirection);
        }
        node.onpaste = event => {
          // Inspect only the text supplied with this paste. Let the browser
          // apply valid edits so selection and undo keep their usual behavior.
          const paste = event.clipboardData?.getData('text/plain');
          if (composing || !paste || /[\u0000-\u001f\u007f-\u009f]/u.test(paste) ||
              paste.length > 4096 ||
              new TextEncoder().encode(node.value.slice(0,node.selectionStart) +
                paste + node.value.slice(node.selectionEnd)).length > 4096) {
            event.preventDefault();
          }
        };
        node.onkeydown = event => {
          if (composing || event.isComposing || event.key !== 'Enter') return;
          if (new TextEncoder().encode(node.value).length <= 4096)
            send({ kind:'submit', target:a, text:node.value });
        };
        node.onsearch = () => {
          if (!composing && !node.value) send({ kind:'submit', target:a, text:'' });
        };
      } else if (op === 16 || op === 17) {
        node = document.createElement('label');
        node.className = 'row field';
        const control = document.createElement('input');
        control.dataset.id = a;
        control.setAttribute('aria-label', text);
        if (op === 16) {
          control.type = 'checkbox';
          control.checked = Boolean(b);
        } else {
          control.type = 'range';
          control.min = 0;
          control.max = c;
          control.value = b;
        }
        control.onchange = () => {
          // Keep the last change to this control, but never move it across a Save.
          for (let i=queue.length-1; i>=0 && queue[i].kind==='change'; i--) {
            if (queue[i].target === a) { queue.splice(i,1); break; }
          }
          queue.push({kind:'change', target:a, label:text, type:control.type,
            x:op === 16 ? Number(control.checked) : control.valueAsNumber});
          deliver();
        };
        node.append(control, document.createTextNode(text));
      } else if (op === 18) {
        function tick() {
          if (held || composing) animation = setTimeout(tick, 32);
          else send({kind:'tick', target:a});
        }
        animation = setTimeout(tick, b);
        continue;
      } else if (op === 20) {
        alpha = 1;
        node = svg('svg', {viewBox:'0 0 '+b+' '+c, width:b, height:c,
          role:a ? 'button' : 'img', 'aria-label':text});
        if (a) {
          node.dataset.id = a;
          node.setAttribute('tabindex', '0');
          const choose = (x,y) => send({kind:'pointer', target:a, x:Math.floor(x), y:Math.floor(y)});
          if (d === 2) {
            node.dataset.pen = 'true';
            node.style.touchAction = 'none';
            node.onpointerdown = event => {
              if (pen || queue.length || !event.isPrimary || event.button !== 0) return;
              root.setPointerCapture(event.pointerId);
              node.focus({preventScroll:true});
              pen = {pointer:event.pointerId,target:a,width:b,height:c,matrix:node.getScreenCTM().inverse()};
              sample(event,'press');
            };
          } else node.onclick = event => {
            const point = new DOMPoint(event.clientX,event.clientY).matrixTransform(node.getScreenCTM().inverse());
            if (point.x >= 0 && point.y >= 0 && point.x < b && point.y < c) choose(point.x,point.y);
          };
          node.onkeydown = event => {
            const key = ['ArrowLeft','ArrowUp','ArrowRight','ArrowDown'].indexOf(event.key);
            if (d && key >= 0) {
              event.preventDefault();
              send({kind:'key', target:a, x:key + 1});
            }
            if (event.key === 'Enter' || event.key === ' ') { event.preventDefault(); choose(b/2,c/2); }
          };
        }
      } else if (op === 21) node = svg('rect', {x:a,y:b,width:c,height:d,fill:rgb(color)});
      else if (op === 22) node = svg('circle', {cx:a,cy:b,r:c,fill:rgb(color)});
      else if (op === 23) node = svg('line', {x1:a,y1:b,x2:c,y2:d,'stroke-width':e,stroke:rgb(color)});
      else if (op === 24) node = svg('polygon', {points:[a,b,c,d,e,f].join(' '),fill:rgb(color)});
      else if (op === 25) {
        node = svg('text', {x:a,y:b,'font-size':c,fill:rgb(color)});
        node.style.whiteSpace = 'pre';
        node.textContent = text;
      } else if (op === 26) node = svg('rect',{x:a,y:b,width:c,height:d,rx:e,fill:rgb(color)});
      else if (op === 27) { alpha = a / 100; continue; }
      if (op > 20 && alpha !== 1) node.setAttribute('opacity',alpha);
      parent.append(node);
      if ([10,14,20].includes(op)) stack.push(node);
    }
    root.replaceChildren(tree);
    root.dataset.frame = index;
    root.ariaBusy = 'false';
    for (const n of root.querySelectorAll('[data-part]')) n.scrollTop = scroll.get(n.dataset.part) ?? 0;
    if (focus) root.querySelector('[data-id="'+focus+'"]')?.focus({preventScroll:true});
    for (const n of root.querySelectorAll('input[type=search]'))
      n.scrollLeft = fields.get(n.dataset.id)?.scrollLeft ?? 0;
    resizing = false;
    if (pen && !stillPresent(pen)) pen = undefined;
    deliver();
    if (pendingSize) requestAnimationFrame(resize);
  };
}
