import { Buffer } from 'node:buffer';

const maxFrame = 4 * 1024 * 1024;
const utf8 = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });

function safe(condition) {
  if (!condition) throw new Error('Invalid gui-v1 stream');
}

function header(line) {
  safe(/^\[-?\d+(?:, -?\d+){8}\]$/.test(line));
  const fields = line.slice(1, -1).split(', ');
  const op = Number(fields[0]);
  const args = fields.map(Number);
  // Only a numeric label carries an arbitrary i64. Do not round it through Number.
  if (op === 13) {
    const n = BigInt(fields[1]);
    safe(BigInt.asIntN(64, n) === n);
    args[1] = fields[1];
  }
  safe(args.every((v, i) => (op === 13 && i === 1) || Number.isSafeInteger(v)));
  safe(args[8] >= 0 && args[8] <= maxFrame);
  return args;
}

// Publish only complete, balanced frames. A tag or payload can straddle reads.
export async function* frames(output) {
  let buffer = Buffer.alloc(0), args, bytes = 0, frame = [];
  for await (const chunk of output) {
    buffer = Buffer.concat([buffer, chunk]);
    while (buffer.length) {
      if (!args) {
        const lf = buffer.indexOf(10);
        if (lf < 0) { safe(buffer.length <= 256); break; }
        safe(lf <= 256);
        args = header(utf8.decode(buffer.subarray(0, lf)));
        bytes += lf + 2 + args[8];
        safe(bytes <= maxFrame && frame.length < 16384);
        buffer = buffer.subarray(lf + 1);
      }
      const n = args[8];
      if (buffer.length <= n) break;
      safe(buffer[n] === 10);
      args[8] = utf8.decode(buffer.subarray(0, n));
      buffer = buffer.subarray(n + 1);
      frame.push(args);
      args = undefined;
      if (frame.at(-1)[0] === 101) {
        validate(frame);
        yield frame;
        bytes = 0;
        frame = [];
      }
    }
  }
  safe(!args && !buffer.length && !frame.length);
}

const rgb = n => n >= 0 && n <= 0xffffff;
const id = n => Number.isInteger(n) && n > 0 && n <= 999999999;

function validate(frame) {
  const stack = [], ids = new Set();
  let timer = false;
  safe(frame[0][0] === 100 && frame.length > 1);
  for (const [i, [op,a,b,c,d,e,f,color,text]] of frame.entries()) {
    const canvas = stack.at(-1) === 20;
    if (op === 11) { safe(stack.length); stack.pop(); continue; }
    if (canvas) {
      safe([21,22,23,24,25,26,27].includes(op) && rgb(color));
      safe([a,b,c,d,e,f].every(n => Math.abs(n) <= 1000000));
      if (op === 25) safe(c >= 1 && c <= 1024 && !/[\r\n]/.test(text));
      if (op === 26) safe(e >= 0);
      if (op === 27) safe(a >= 0 && a <= 100);
      if (op === 21 || op === 26) safe(c >= 0 && d >= 0);
      if (op === 22) safe(c >= 0);
      if (op === 23) safe(e > 0);
      continue;
    }
    if (op === 100) { safe(i === 0 && [a,b,c].every(rgb)); continue; }
    if (op === 101) { safe(i === frame.length - 1 && !stack.length); continue; }
    safe([10,12,13,14,15,16,17,18,19,20].includes(op));
    if (op === 10) safe((a === 0 || a === 1) && /^[a-z][a-z0-9-]{0,63}$/.test(text));
    if (op === 14) safe([0,1,2].includes(b));
    if (op === 16) safe(b === 0 || b === 1);
    if (op === 17) safe(b >= 0 && b <= c && id(c));
    if (op === 18) {
      safe(!timer && stack.length === 0 && b >= 16 && b <= 60000);
      timer = true;
    }
    if (op === 19) safe(frame.length === 3 && b >= 0 && b <= 999999999 &&
      (c === 0 || c === 1) && /^[a-z][a-z0-9.-]{0,63}$/.test(text));
    if (op === 20) safe((d === 0 || ((d === 1 || d === 2 || d === 3) && id(a))) && b > 0 && c > 0 && b <= 1000000 && c <= 1000000);
    if ((op >= 14 && op <= 19) || (op === 20 && a !== 0)) {
      safe(!stack.includes(14) && id(a) && !ids.has(a));
      ids.add(a);
    }
    if ([10,14,20].includes(op)) { stack.push(op); safe(stack.length <= 64); }
  }
}

export function encode(event, frame, capture) {
  const { kind, target, x, y, text } = event;
  if (kind === 'resize' && id(x) && id(y)) return 'R\n' + x + '\n' + y + '\n';
  const control = frame.find(([op,n]) => [14,15,16,17,18,20].includes(op) && n === target);
  if (kind === 'cancel') {
    safe(id(target) && target === capture && Number.isInteger(x) && x >= 1 && x <= 6);
    return 'C\n' + target + '\n' + x + '\n';
  }
  safe(id(target) && control);
  if (control[0] === 20 && control[4] === 3) {
    if (kind === 'press') safe(capture === undefined);
    if (kind === 'drag' || kind === 'release') safe(target === capture);
  }
  if (control[0] === 14 && kind === 'activate') return 'A\n' + target + '\n';
  if (control[0] === 15 && kind === 'submit') {
    safe(typeof text === 'string' && !/[\r\n\0]/.test(text) && Buffer.byteLength(text) <= 4096);
    return 'T\n' + target + '\n' + text + '\n';
  }
  if (control[0] === 18 && kind === 'tick') return 'F\n' + target + '\n';
  if (kind === 'change' && (control[0] === 16 || control[0] === 17)) {
    safe(Number.isInteger(x) && x >= 0 && x <= (control[0] === 16 ? 1 : control[3]));
    return 'V\n' + target + '\n' + x + '\n';
  }
  if (control[0] === 20 && control[4] >= 1 && kind === 'key') {
    safe(Number.isInteger(x) && x >= 1 && x <= 4);
    return 'K\n' + target + '\n' + x + '\n';
  }
  const op = kind === 'pointer' ? 'P' : control[4] >= 2 &&
    new Map([['press','D'], ['drag','M'], ['release','U']]).get(kind);
  safe(control[0] === 20 && op && Number.isInteger(x) && Number.isInteger(y));
  safe(x >= 0 && y >= 0 && x < control[2] && y < control[3]);
  return op + '\n' + target + '\n' + x + '\n' + y + '\n';
}
