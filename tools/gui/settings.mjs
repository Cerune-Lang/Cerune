// A host-selected store. Programs supply simple keys, never paths.
import { closeSync, lstatSync, openSync, readFileSync, renameSync, unlinkSync, writeFileSync } from 'node:fs';
import { randomUUID } from 'node:crypto';

const schema = 'cerune-settings-v1';
const valid = v => Number.isInteger(v) && v >= 0 && v <= 999999999;

function read(path) {
  let stat;
  try { stat = lstatSync(path); }
  catch (e) { if (e.code === 'ENOENT') return {}; throw e; }
  if (!stat.isFile() || stat.size > 65536) throw Error('Expected a small settings file');
  const doc = JSON.parse(readFileSync(path, 'utf8'));
  if (doc.schema !== schema || Object.keys(doc).length !== 2 ||
      !doc.values || typeof doc.values !== 'object' || Array.isArray(doc.values) ||
      Object.keys(doc.values).length > 256 || Object.entries(doc.values).some(([k,v]) =>
        !/^[a-z][a-z0-9.-]{0,63}$/.test(k) || !valid(v))) throw Error('Invalid settings');
  return doc.values;
}

function save(path, key, value) {
  const temp = path + '.' + randomUUID() + '.tmp';
  const fd = openSync(temp,'wx',0o600);
  try {
    try {
      const values = {...read(path), [key]:value};
      if (Object.keys(values).length > 256) throw Error('Too many keys');
      writeFileSync(fd, JSON.stringify({schema,values},null,2) + '\n');
    } finally { closeSync(fd); }
    renameSync(temp,path);
  } catch (error) { unlinkSync(temp); throw error; }
}

export function setting(path, [,id,value,write,,,,,key]) {
  let result = value, status = 0;
  if (!path) status = 2;
  else {
    try {
      if (write) save(path,key,value);
      else {
        const values = read(path);
        if (Object.hasOwn(values,key)) result = values[key];
        else status = 1;
      }
    } catch { status = 3; }
  }
  return 'S\n' + id + '\n' + result + '\n' + status + '\n';
}
