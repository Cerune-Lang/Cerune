// Release exercise for the counter created by "cerune project init".
const assert = require('node:assert/strict');
const { spawnSync } = require('node:child_process');
const { createHash } = require('node:crypto');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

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

function verify(compilerPath, projectPath, buildPath, scratch) {
  const compiler = fs.realpathSync(compilerPath);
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

function main(args) {
  if (args.length !== 3) throw new Error('usage: node verify-project-counter.cjs <cerune> <project-directory> <native-build-directory>');
  const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'cerune-counter-'));
  try {
    console.log(JSON.stringify(verify(...args, scratch), null, 2));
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
