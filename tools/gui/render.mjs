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
  let held, selecting, composing = false;
  root.addEventListener('compositionstart', () => { composing = true; });
  function finishComposition() {
    if (!composing) return;
    composing = false;
    resize();
  }
  root.addEventListener('compositionend', finishComposition);
  root.addEventListener('focusout', finishComposition);
  root.addEventListener('pointerdown', e => {
    if (e.isPrimary && e.button === 0 && held === undefined) {
      held = e.pointerId;
      if (e.target.type === 'search') selecting = held;
    }
  });
  function send(event) {
    if (root.ariaBusy === 'true') return;
    clearTimeout(animation);
    root.ariaBusy = 'true';
    window.notify({ ...event, frame: Number(root.dataset.frame) });
  }
  // Keep capture on the persistent root. Resolve coordinates in the current frame.
  let pen, started, queue = [];
  function controlFor({target,type,label,max,view,mode}) {
    const el = root.querySelector('[data-id="'+target+'"]');
    if (!el || el.getAttribute('aria-label') !== label) return;
    if (type === 'pen') return el.dataset.pen === String(mode) && el.getAttribute('viewBox') === view ? el : undefined;
    if (el.type === type && (type !== 'range' || el.max === max)) return el;
  }
  function stillPresent(event) {
    if (event.kind === 'activate')
      return root.querySelector('button[data-id="'+event.target+'"]')?.textContent === event.label;
    return !!controlFor(event);
  }
  function deliver() {
    if (root.ariaBusy === 'true') return;
    queue = queue.filter(stillPresent);
    if (!queue.length) return;
    const head = queue.shift();
    const {label, type, max, view, mode, ...event} = head;
    if (mode === 3 && event.kind === 'press') started = head;
    if (event.kind === 'release' || event.kind === 'cancel') started = undefined;
    send(event);
  }
  function enqueue(ev) {
    const last = queue.at(-1);
    if ((ev.kind === 'drag' || ev.type === 'range') && last?.kind === ev.kind &&
        last.target === ev.target) queue.pop();
    if (queue.length < 254 || ['release','cancel'].includes(ev.kind) && queue.length < 255) queue.push(ev);
    deliver();
  }
  function finish(pointer) {
    if (held === pointer) held = undefined;
    if (selecting !== undefined && selecting === pointer) {
      selecting = undefined;
      requestAnimationFrame(resize);
    }
    if (pen && pen.pointer === pointer) {
      pen = undefined;
      if (root.hasPointerCapture(pointer)) root.releasePointerCapture(pointer);
    }
  }
  function cancel(pointer, reason) {
    const spec = pen?.pointer === pointer ? pen?.spec : undefined;
    finish(pointer);
    if (spec?.mode === 3) enqueue({...spec,kind:'cancel',x:reason});
  }
  function begin(e, el, spec) {
    if (pen || held !== undefined || !e.isPrimary || e.button !== 0 || queue.length >= 254) return;
    e.preventDefault();
    root.setPointerCapture(e.pointerId);
    el.focus({preventScroll:true});
    pen = {pointer:e.pointerId, spec};
    if (spec.type === 'pen') sample(e,'press');
  }
  function sample(e, kind) {
    if (!pen || e.pointerId !== pen.pointer) return;
    const spec = pen.spec;
    const el = controlFor(spec);
    if (!el) return finish(e.pointerId);
    if (spec.type === 'range') {
      const box = el.getBoundingClientRect();
      const fraction = (e.clientX-box.left-8)/Math.max(1,box.width-16);
      const x = Math.round(Number(el.max)*Math.max(0,Math.min(1,fraction)));
      el.value = x;
      if (x !== pen.last) {
        pen.last = x;
        enqueue({...spec,kind:'change',x});
      }
      return;
    }
    const matrix = el.getScreenCTM();
    if (!matrix) return cancel(e.pointerId,2);
    const p = new DOMPoint(e.clientX,e.clientY).matrixTransform(matrix.inverse());
    const clamp = (n, limit) => Math.min(limit-1,Math.max(0,Math.floor(n)));
    const {width,height} = el.viewBox.baseVal;
    if (spec.mode === 3 && kind === 'release' &&
        (p.x < 0 || p.y < 0 || p.x >= width || p.y >= height)) return cancel(e.pointerId,5);
    enqueue({...spec,kind,x:clamp(p.x,width),y:clamp(p.y,height)});
  }
  root.onpointermove = e => sample(e,'drag');
  window.addEventListener('pointerup', e => {
    if (e.button !== 0) return;
    sample(e,'release');
    finish(e.pointerId);
  });
  window.addEventListener('pointercancel', e => cancel(e.pointerId,2));
  root.addEventListener('lostpointercapture', e => {
    if (e.target === root) cancel(e.pointerId,2);
  });
  window.addEventListener('blur', () => {
    cancel(held,3);
    if (root.contains(document.activeElement)) document.activeElement.blur();
  });
  window.addEventListener('keydown', e => {
    if (e.key === 'Tab' || e.key === 'Escape') cancel(held,e.key === 'Tab' ? 6 : 1);
  });
  function resize() {
    if (selecting !== undefined || composing || !pendingSize || root.ariaBusy === 'true') return;
    pendingSize = false;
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
    const active = document.activeElement;
    const focus = active?.dataset.id;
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
        node.onclick = () => enqueue({kind:'activate', target:a, label:node.textContent});
      } else if (op === 15) {
        node = document.createElement('input');
        node.type = 'search';
        node.dataset.id = a;
        node.setAttribute('aria-label', text);
        node.placeholder = text;
        const old = fields.get(String(a));
        if (old?.getAttribute('aria-label') === text) {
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
        const spec = {target:a,label:text,type:control.type,max:control.max};
        if (op === 17) {
          control.style.touchAction = 'none';
          control.onpointerdown = e => begin(e,control,spec);
        }
        control.onchange = () => {
          if (pen?.spec.target === a) return;
          enqueue({...spec,kind:'change',x:op === 16 ? Number(control.checked) : control.valueAsNumber});
        };
        node.append(control, document.createTextNode(text));
      } else if (op === 18) {
        function tick() {
          if (held !== undefined || composing) animation = setTimeout(tick, 32);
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
          if (d >= 2) {
            node.dataset.pen = String(d);
            node.style.touchAction = 'none';
            node.onpointerdown = e => begin(e,node,{
              target:a,type:'pen',mode:d,label:text,view:node.getAttribute('viewBox')
            });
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
    const next = focus && root.querySelector('[data-id="'+focus+'"]');
    if (next && next.tagName === active.tagName && next.type === active.type &&
        next.getAttribute('aria-label') === active.getAttribute('aria-label') &&
        (next.tagName !== 'BUTTON' || next.textContent === active.textContent))
      next.focus({preventScroll:true});
    for (const n of root.querySelectorAll('input[type=search]'))
      n.scrollLeft = fields.get(n.dataset.id)?.scrollLeft ?? 0;
    if (pen && !controlFor(pen.spec)) finish(pen.pointer);
    if (started && !controlFor(started)) {
      // The old ID may no longer exist. End only a press delivered to the app.
      queue = queue.filter(stillPresent);
      const target = started.target;
      started = undefined;
      send({kind:'cancel',target,x:4});
    } else deliver();
    if (pendingSize) requestAnimationFrame(resize);
  };
}
