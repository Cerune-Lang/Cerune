const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');

// Deliberately limited to inline links/images and reference definitions used in
// repository guides. No network, anchor validation, or semantic-status claims.
function destinations(markdown, navigationOnly = false) {
  let fence = null;
  const links = [];
  // The general check also validates images and unused reference definitions.
  const references = new Map();
  const used = new Set();
  const label = text => text.trim().replace(/\s+/g, ' ').toLowerCase();
  if (navigationOnly) markdown = markdown.replace(/<!--[\s\S]*?(?:-->|$)/g, '');
  for (const line of markdown.split(/\r?\n/)) {
    const marker = line.match(/^ {0,3}(`{3,}|~{3,})/);
    if (marker) {
      if (!fence) fence = marker[1];
      else if (marker[1][0] === fence[0] && marker[1].length >= fence.length) fence = null;
      continue;
    }
    if (fence || /^( {4}|\t)/.test(line)) continue;
    const prose = line.replace(/(`+).*?\1/g, '');
    const inline = /\[[^\]\n]*\]\(\s*(<[^>\n]*>|[^\s)]+)(?:\s+["'][^]*?["'])?\s*\)/g;
    for (const match of prose.matchAll(inline)) {
      if (navigationOnly && prose[match.index - 1] === '!') continue;
      links.push(match[1].replace(/^<|>$/g, ''));
    }
    const reference = prose.match(/^ {0,3}\[([^\]]+)\]:\s*(<[^>]*>|\S+)/);
    if (reference) {
      const dest = reference[2].replace(/^<|>$/g, '');
      if (!navigationOnly) links.push(dest);
      else if (!references.has(label(reference[1]))) references.set(label(reference[1]), dest);
    } else if (navigationOnly) {
      for (const match of prose.matchAll(/(!?)\[([^\[\]]*)\](?:\[([^\[\]]*)\])?(?!\()/g)) {
        if (!match[1]) used.add(label(match[3] || match[2]));
      }
    }
  }
  for (const id of used) if (references.has(id)) links.push(references.get(id));
  return links;
}

// A tracked source file and each directory above it lead to the same experiment.
function experimentTargets(tracked) {
  const targets = new Map();
  for (const file of tracked) {
    const experiment = /^(experiments\/[^/]+)\//.exec(file)?.[1];
    if (!experiment) continue;
    for (let name = file; name !== 'experiments'; name = path.posix.dirname(name)) {
      targets.set(name, experiment);
    }
  }
  return targets;
}

function check(root, files, tracked = files) {
  const known = new Set(files);
  const targets = experimentTargets(tracked);
  const missing = new Map(['experiments/README.md', 'experiments/README.en.md']
    .map(guide => [guide, new Set(targets.values())]));
  const errors = [];
  const docs = files.filter(file => file.endsWith('.md'));
  if (docs.length === 0) errors.push('No Markdown files found. Check the Git checkout and ignored paths.');
  let links = 0;
  for (const file of docs) {
    let markdown;
    try { markdown = fs.readFileSync(path.join(root, file), 'utf8'); }
    catch { errors.push(file + ': missing tracked document'); continue; }
    if (/https:\/\/github\.com\/Hokutaka\/Cerune(?:[/#?\s)]|$)/i.test(markdown)) {
      errors.push(file + ': obsolete Cerune repository URL');
    }
    const remaining = missing.get(file);
    const navigation = remaining && new Set(destinations(markdown, true));
    for (const dest of destinations(markdown)) {
      if (/^(?:[a-z][a-z0-9+.-]*:|\/\/|#)/i.test(dest)) continue;
      let relative;
      try { relative = decodeURIComponent(dest.split(/[?#]/)[0]); }
      catch { errors.push(file + ': invalid URL encoding: ' + dest); continue; }
      if (!relative) continue;
      links++;
      const resolved = path.posix.normalize(relative.startsWith('/')
        ? relative.slice(1) : path.posix.join(path.posix.dirname(file), relative));
      // Validate against Git's file set, so local ignored files cannot hide
      // broken links in CI. Exact names also catch case-only Windows mistakes.
      const target = resolved.replace(/\/$/, '');
      if (!known.has(resolved) && !files.some(name => name.startsWith(target + '/'))) {
        errors.push(file + ': missing local target: ' + dest);
      } else if (navigation?.has(dest)) {
        remaining.delete(targets.get(target));
      }
    }
    // GitHub discovers these policies by their root filenames.
    const policy = /^(translations\/)?(ACCESSIBILITY|CODE_OF_CONDUCT|CONTRIBUTING|SECURITY)(\.en)?\.md$/.exec(file);
    if (policy) {
      const pair = [policy[2] + '.md', 'translations/' + policy[2] + '.en.md'];
      if (!pair.includes(file)) errors.push(file + ': unexpected policy filename');
      else if (!known.has(pair[0]) || !known.has(pair[1])) errors.push(file + ': missing policy translation');
      continue;
    }
    const guide = /^(?:docs|examples|experiments)\//.test(file) || /^README(?:\.en)?\.md$/.test(file);
    if (!guide) continue;
    let partner;
    if (file.endsWith('.ja.md')) partner = file.replace(/\.ja\.md$/, '.en.md');
    else if (file.endsWith('.en.md')) partner = file.endsWith('README.en.md')
      ? file.replace(/README\.en\.md$/, 'README.md') : file.replace(/\.en\.md$/, '.ja.md');
    else if (file.endsWith('README.md')) partner = file.replace(/README\.md$/, 'README.en.md');
    else { errors.push(file + ': use .ja.md/.en.md or README.md/README.en.md'); continue; }
    if (!known.has(partner)) errors.push(file + ': missing translation: ' + partner);
  }
  for (const [guide, experiments] of missing) {
    for (const name of experiments) errors.push(guide + ': add a local link to ' + name + '/ or a file inside it');
  }
  return { errors, documents: docs.length, links };
}

if (require.main === module) {
  const root = path.resolve(__dirname, '..');
  const list = (...args) => execFileSync('git', ['ls-files', '-z', ...args], { cwd: root, encoding: 'utf8' })
    .split('\0').filter(Boolean);
  const tracked = list('--cached');
  const files = new Set([...tracked, ...list('--others', '--exclude-standard')]);
  const result = check(root, [...files], tracked);
  for (const error of result.errors) console.error(error);
  console.log('Documentation: ' + result.documents + ' files, ' + result.links + ' local links, ' + result.errors.length + ' errors');
  process.exitCode = result.errors.length ? 1 : 0;
}
module.exports = { check, destinations };
