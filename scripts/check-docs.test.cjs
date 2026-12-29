const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { test } = require('node:test');
const { check, destinations } = require('./check-docs.cjs');
test('an empty Git selection cannot report a successful documentation check', () => {
  for (const files of [[], ['src/main.rs']]) {
    assert.match(check(__dirname, files).errors[0], /No Markdown files/);
  }
});

function fixture(t, entries) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'cerune-docs-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  for (const [name, content] of Object.entries(entries)) {
    fs.mkdirSync(path.dirname(path.join(root, name)), { recursive: true });
    fs.writeFileSync(path.join(root, name), content);
  }
  return { root, files: Object.keys(entries) };
}
test('relative files, directories, encoded names, references, and translations', t => {
  const f = fixture(t, {
    'docs/README.md': '[English](README.en.md)\n[code](../src/a.rs#part)\n[dir](../src/)\n[space](<../src/a b.rs>)\n[id]: ../src/a%20b.rs "source"',
    'docs/README.en.md': '[JP](README.md)\n[other](https://github.com/Hokutaka/stelle)\n[anchor](#local)',
    'docs/topic.ja.md': '[EN](topic.en.md)',
    'docs/topic.en.md': '[JA](topic.ja.md)',
    'src/a.rs': '', 'src/a b.rs': '', 'SECURITY.md': '方針', 'translations/SECURITY.en.md': 'Policy',
  });
  assert.deepEqual(check(f.root, f.files).errors, []);
});
test('missing target and case mismatch fail even if an ignored file exists', t => {
  const f = fixture(t, { 'README.md': '[bad](missing.md)\n[case](readme.en.md)', 'README.en.md': '' });
  fs.writeFileSync(path.join(f.root, 'missing.md'), '');
  assert.equal(check(f.root, f.files).errors.length, 2);
});
test('missing Japanese and English partners and unnamed public guides fail', t => {
  const f = fixture(t, { 'docs/a.ja.md': '', 'docs/b.en.md': '', 'examples/README.md': '', 'experiments/note.md': '' });
  assert.equal(check(f.root, f.files).errors.length, 4);
});
test('both experiment guides can link to a directory, README or source at any depth', t => {
  const f = fixture(t, {
    'experiments/README.md': '[A](./gui/) [B](db/native.rs#main) [C](<new lab/src/>)',
    'experiments/README.en.md': '[one](gui/README.en.md) [two](db) [three][lab]\n\n[lab]: new%20lab/src/test.ceru "example"',
    'experiments/gui/README.md': '', 'experiments/gui/README.en.md': '',
    'experiments/db/native.rs': '', 'experiments/new lab/src/test.ceru': '',
  });
  assert.deepEqual(check(f.root, f.files).errors, []);
});

test('a missing experiment is reported for each guide that omits it', t => {
  const f = fixture(t, {
    'experiments/README.md': '[check](images/) [brief](k/run.k)',
    'experiments/README.en.md': '[image](images/run.ceru)',
    'experiments/k/run.k': '', 'experiments/images/run.ceru': '',
    'experiments/image/first.ceru': '', 'experiments/image/second.ceru': '',
  });
  const { errors } = check(f.root, f.files);
  assert.equal(errors.length, 3);
  assert.equal(errors.filter(error => error.includes('experiments/image/')).length, 2);
  assert.match(errors.find(error => error.includes('experiments/k/')), /^experiments\/README\.en\.md/);
});

test('an experiment needs a local link readers can follow outside sample code', t => {
  const f = fixture(t, {
    'experiments/README.md': '```md\n[one](k/)\n```\n`[two](k/)`\n    [three](k/run.k)',
    'experiments/README.en.md': '![pic](k/plot.png) [online](https://example.org/experiments/k/)\n<!-- [hidden](k/) -->\n\n[unused]: k/',
    'experiments/k/run.k': '', 'experiments/k/plot.png': '',
  });
  const { errors } = check(f.root, f.files);
  assert.equal(errors.length, 2);
  for (const error of errors) assert.match(error, /experiments\/k\//);
});

test('only tracked experiments and tracked targets count toward coverage', t => {
  const f = fixture(t, {
    'experiments/README.md': '[run](k/) [draft](../draft.txt)',
    'experiments/README.en.md': '[local](k/generated.txt)',
    'experiments/k/run.k': '', 'experiments/k/generated.txt': '',
    'experiments/scratch/local.ceru': '', 'experiments/top.txt': '', 'draft.txt': '',
  });
  const tracked = ['experiments/README.md', 'experiments/README.en.md', 'experiments/k/run.k', 'experiments/top.txt'];
  const { errors } = check(f.root, f.files, tracked);
  assert.equal(errors.length, 1);
  assert.match(errors[0], /^experiments\/README\.en\.md.*experiments\/k\//);
});

test('old Cerune URL is rejected without rejecting other projects', t => {
  const f = fixture(t, { 'README.md': '[old](https://github.com/Hokutaka/Cerune/issues/81)', 'README.en.md': '' });
  assert.match(check(f.root, f.files).errors[0], /obsolete/);
});
test('code examples are not mistaken for documentation links', () => {
  assert.deepEqual(destinations('```md\n[x](missing)\n```\n~~~\n[y](missing)\n~~~\n`[z](missing)`\n    [indented](missing)\n![real](image.png)'), ['image.png']);
});

test('GitHub policies have root Japanese and translated English copies', t => {
  const f = fixture(t, {
    'CODE_OF_CONDUCT.md': '', 'translations/CODE_OF_CONDUCT.en.md': '',
    'translations/CONTRIBUTING.en.md': '', 'SECURITY.md': '', 'ACCESSIBILITY.en.md': '',
  });
  assert.equal(check(f.root, f.files).errors.length, 3);
});
