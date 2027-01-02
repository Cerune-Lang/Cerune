'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { buildAllSvgs, syncOrCheck } = require('./generate-readme-svgs.cjs');

const ROOT = path.resolve(__dirname, '..');
const OUT_DIR = path.join(ROOT, 'docs', 'images', 'readme');

test('generated SVG set has expected count and valid XML/accessibility attributes', () => {
  const svgs = buildAllSvgs();
  assert.equal(svgs.size, 18);
  for (const [name, content] of svgs) {
    assert.match(content, /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg"/, name);
    assert.match(content, /<\/svg>\n$/, name);
    assert.ok(!content.includes('\r\n'), `${name} should use LF line endings`);
    if (name.startsWith('divider.')) {
      assert.match(content, /role="presentation" aria-hidden="true"/, name);
    } else {
      assert.match(content, /role="img" aria-label="[^"]+"/, name);
    }
  }
});

test('committed README SVGs match generator output', () => {
  const result = syncOrCheck(OUT_DIR, true);
  assert.deepEqual(result.mismatches, []);
});

test('every README picture reference points to an existing generated SVG with matching language', () => {
  const svgs = buildAllSvgs();
  for (const [readmeFile, lang] of [['README.md', 'ja'], ['README.en.md', 'en']]) {
    const markdown = fs.readFileSync(path.join(ROOT, readmeFile), 'utf8');
    const refs = [...markdown.matchAll(/(?:src|srcset)="(docs\/images\/readme\/[^"]+)"/g)].map(m => m[1]);
    assert.ok(refs.length > 0, `${readmeFile} should reference README SVGs`);
    for (const rel of refs) {
      const base = path.posix.basename(rel);
      assert.ok(svgs.has(base), `${readmeFile} references unknown SVG: ${rel}`);
      assert.ok(fs.existsSync(path.join(ROOT, rel)), `${readmeFile} missing file on disk: ${rel}`);
      if (!base.startsWith('divider.')) {
        assert.ok(base.includes(`.${lang}.`), `${readmeFile} should reference .${lang}. SVG, got ${base}`);
      }
    }
  }
});
