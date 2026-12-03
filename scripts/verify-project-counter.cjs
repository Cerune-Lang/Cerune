// Release exercise for the counter created by "cerune project init".
const assert = require('node:assert/strict');
const { spawnSync } = require('node:child_process');
const { createHash } = require('node:crypto');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { archiveTool } = require('./archive-tool.cjs');

function run(executable, args, cwd, timeout) {
  const result = spawnSync(executable, args, {
    cwd, input: Buffer.alloc(0), timeout, killSignal: 'SIGKILL', maxBuffer: 8 * 1024 * 1024,
  });
  if (result.error) throw result.error;
  assert.equal(result.status, 0, `exit ${result.status ?? result.signal}: ${result.stderr.toString().slice(0, 2048)}`);
  assert.equal(result.stderr.length, 0, 'expected empty stderr');
  return result.stdout;
}

function hash(bytes) {
  return createHash('sha256').update(bytes).digest('hex');
}

function verify(compiler, projectPath, buildPath, scratch) {
  const project = fs.realpathSync(projectPath);
  const target = {win32: 'x86_64-pc-windows-msvc', linux: 'x86_64-unknown-linux-gnu'}[process.platform];
  assert.ok(process.arch === 'x64' && target, 'requires x64 Windows or Linux');
  const name = process.platform === 'win32' ? 'program.exe' : 'program';
  const manifestBytes = fs.readFileSync(path.join(buildPath, 'manifest.json'));
  const build = JSON.parse(manifestBytes);
  const {plan, source_sha256} = build.project;
  assert.equal(build.status, 'success');
  assert.equal(build.target, target);
  assert.equal(build.executable, name);
  assert.equal(plan.schema, 'cerune-project-native-build-plan-v1');
  assert.equal(plan.target, target);
  assert.equal(plan.application, 'count');
  assert.equal(plan.entry, 'src/main.ceru');
  assert.match(source_sha256, /^[0-9a-f]{64}$/);

  // Both the plan and the workers use the same snapshot of the case declarations.
  const cases = path.join(scratch, 'Cerune.test.toml');
  fs.copyFileSync(path.join(project, 'Cerune.test.toml'), cases);
  const options = ['--manifest', 'Cerune.toml', '--tests'];
  const readPlan = (directory, file) => JSON.parse(run(compiler,
    ['project', 'test', 'plan', ...options, file, '--json'], directory, 10_000));
  const required = readPlan(path.join(__dirname, '../examples/project'), 'Cerune.test.toml');
  const actual = readPlan(project, cases);
  for (const [key, expected] of Object.entries(required.tests)) {
    assert.deepEqual(actual.tests[key], expected, `required counter case changed: ${key}`);
  }
  const suite = JSON.parse(run(compiler,
    ['project', 'test', ...options, cases, '--allow-read', '.', '--json'], project, 130_000));
  assert.equal(suite.schema, 'cerune-project-test-result-v2');
  assert.equal(suite.project, plan.project);
  assert.deepEqual(Object.keys(suite.tests), Object.keys(actual.tests));
  for (const [key, result] of Object.entries(suite.tests)) {
    assert.equal(result.passed, true, key);
    assert.deepEqual(result.runs.map(r => r.route), actual.tests[key].routes);
    for (const {result: observation} of result.runs) assert.equal(observation.status, 'PASS', key);
  }
  assert.equal(suite.tests['next-negative'].entry, plan.entry);
  for (const run of suite.tests['next-negative'].runs) {
    assert.equal(run.result.source_sha256, source_sha256, 'candidate was built from different sources');
  }

  // Execute a private copy so the receipt identifies the bytes used for this run.
  const bytes = fs.readFileSync(path.join(buildPath, name));
  const candidate = path.join(scratch, name);
  fs.writeFileSync(candidate, bytes, {flag: 'wx', mode: 0o700});
  const stdout = run(candidate, ['-2'], scratch, 10_000);
  assert.deepEqual(stdout, Buffer.from('-1\n'), 'candidate stdout differs');
  return {
    schema: 'cerune-counter-candidate-v1', suite,
    candidate: { application: plan.application, target, executable: name, sha256: hash(bytes),
      build_manifest_sha256: hash(manifestBytes), source_sha256, args: ['-2'],
      stdout: stdout.toString(), stderr: '', exit_code: 0 },
  };
}

function packageCounter(compiler, buildDir, output, scratch, candidate) {
  const packed = path.join(scratch, 'release');
  const archive = path.join(scratch, 'count.tar.gz');
  const extracted = path.join(scratch, 'extracted');
  run(compiler, ['release', 'native', buildDir, '-o', packed], scratch, 60_000);
  const sums = fs.readFileSync(path.join(packed, 'SHA256SUMS'), 'utf8');
  const tar = archiveTool();
  run(tar, ['-czf', archive, '-C', packed, '.'], scratch, 60_000);
  fs.mkdirSync(extracted);
  run(tar, ['-xzf', archive, '-C', extracted], scratch, 60_000);

  // Compare to the checksums written by release native before archiving.
  assert.equal(fs.readFileSync(path.join(extracted, 'SHA256SUMS'), 'utf8'), sums);
  for (const line of sums.trimEnd().split('\n')) {
    const fields = /^([0-9a-f]{64})  (.+)$/.exec(line);
    assert.ok(fields, 'invalid release checksum record');
    const [, expected, file] = fields;
    assert.equal(hash(fs.readFileSync(path.join(extracted, file))), expected, file);
  }
  const release = JSON.parse(fs.readFileSync(path.join(extracted, 'release.json'), 'utf8'));
  const entry = 'build/' + candidate.executable;
  assert.equal(release.entry, entry);
  assert.equal(release.target, candidate.target);
  const manifestHash = hash(fs.readFileSync(path.join(extracted, 'build', 'manifest.json')));
  assert.equal(manifestHash, candidate.build_manifest_sha256, 'build record changed after candidate verification');
  const executable = path.join(extracted, entry);
  const exeHash = hash(fs.readFileSync(executable));
  assert.equal(exeHash, candidate.sha256, 'executable changed after candidate verification');
  const stdout = run(executable, candidate.args, extracted, 10_000);
  assert.deepEqual(stdout, Buffer.from(candidate.stdout), 'extracted stdout differs');
  const archiveHash = hash(fs.readFileSync(archive));
  fs.copyFileSync(archive, output, fs.constants.COPYFILE_EXCL);
  return {
    archive: path.basename(output), archive_sha256: archiveHash, entry, executable_sha256: exeHash,
    build_manifest_sha256: manifestHash, args: candidate.args, stdout: stdout.toString(), stderr: '', exit_code: 0,
  };
}

function main(args) {
  const [cliPath, project, buildPath, option, archivePath] = args;
  if (args.length !== 3 && !(args.length === 5 && option === '--package' && archivePath.endsWith('.tar.gz'))) {
    throw new Error('usage: node verify-project-counter.cjs <cerune> <project-directory> <native-build-directory> [--package <new-file.tar.gz>]');
  }
  const compiler = fs.realpathSync(cliPath);
  const build = fs.realpathSync(buildPath);
  let output;
  if (archivePath) {
    output = path.join(fs.realpathSync(path.dirname(archivePath)), path.basename(archivePath));
    const relative = path.relative(build, output);
    assert.ok(relative.startsWith('..' + path.sep) || path.isAbsolute(relative), 'archive must be outside the build directory');
    assert.ok(!fs.existsSync(output), 'output archive already exists');
  }
  const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'cerune-counter-'));
  try {
    const verification = verify(compiler, project, build, scratch);
    const report = output ? {
      schema: 'cerune-counter-distribution-v1', verification,
      distribution: packageCounter(compiler, build, output, scratch, verification.candidate),
    } : verification;
    console.log(JSON.stringify(report, null, 2));
  } finally {
    fs.rmSync(scratch, {recursive: true, force: true});
  }
}

try {
  main(process.argv.slice(2));
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
