'use strict';
// Run against the extracted kit, with a new home used only by this test.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {createHash} = require('node:crypto');
const {execFileSync, spawnSync} = require('node:child_process');

assert.equal(process.argv.length, 4, 'usage: node scripts/test-user-install.cjs <kit> <new-home>');
assert(['linux', 'darwin'].includes(process.platform));
const kit = path.resolve(process.argv[2]);
const home = path.resolve(process.argv[3]);
const setup = path.join(kit, 'cerune');
const read = file => fs.readFileSync(file, 'utf8');
const write = (file, contents) => fs.writeFileSync(file, contents);
const version = JSON.parse(read(path.join(kit, 'cerune-kit.json'))).version;
const local = path.join(home, '.local');
const root = path.join(local, 'share', 'cerune');
const bin = path.join(root, 'bin');
const cerune = path.join(bin, 'cerune');
const gui = path.join(bin, 'cerune-gui');
const bash = path.join(home, '.bashrc');
const login = path.join(home, '.profile');
const zsh = path.join(home, '.zshrc');
const env = {HOME: home, SHELL: '/bin/bash', PATH: '/usr/bin:/bin'};
const install = ['install', '--user'];
const withPath = [...install, '--path'];
const remove = ['uninstall', '--user'];
fs.mkdirSync(home, {mode: 0o700}); // Reject any existing path, including a symlink.
function run(exe, args, status = 0) {
    const result = spawnSync(exe, args, {env, cwd: home, encoding: 'utf8', timeout: 60000});
    assert.ifError(result.error);
    assert.equal(result.status, status, [exe, ...args, result.stderr].join(' '));
    if (status) assert.match(result.stderr, /^cerune: (?:usage: cerune uninstall |(?:un)?install:)/);
    return result.stdout;
}
function checkPath(shell, commands) {
    const lines = run(shell, ['-c', commands +
        '; command -v cerune; command -v cerune-gui; printf "%s\\n" "$PATH"']).trimEnd().split('\n');
    assert.deepEqual(lines, [cerune, gui, bin + ':' + env.PATH]);
}

const original = '# local preferences without a final newline';
const other = '# edits made later\n';
write(bash, original);
fs.chmodSync(bash, 0o640);
write(login, '# login\n');
run(setup, [...withPath, '--path'], 1);
run(setup, [...remove, 'other'], 1);
assert(!fs.existsSync(local));

fs.mkdirSync(path.join(home, 'other'));
fs.symlinkSync('other', local);
run(setup, install, 1);
assert.deepEqual(fs.readdirSync(path.join(home, 'other')), []);
fs.unlinkSync(local);
fs.mkdirSync(root, {recursive: true});
write(path.join(root, 'notes'), 'mine');
run(setup, install, 1);
run(setup, remove, 1);
assert.equal(read(path.join(root, 'notes')), 'mine');
fs.renameSync(root, path.join(home, 'existing'));

run(setup, install);
assert.equal(read(bash), original);
assert.equal(read(login), '# login\n');
assert.equal(run(cerune, ['--version']), 'cerune ' + version + '\n');
assert.match(run(cerune, ['doctor']), /gui: installed/);
assert.equal(fs.realpathSync(gui), fs.realpathSync(path.join(root, 'kit/gui/cerune-gui')));
fs.accessSync(gui, fs.constants.X_OK);

// A tar extraction that lost the GUI's execute bit must not replace a working kit.
const damaged = path.join(home, 'not-executable');
fs.mkdirSync(path.join(damaged, 'gui'), {recursive: true});
const partial = JSON.parse(read(path.join(kit, 'cerune-kit.json')));
partial.files = Object.fromEntries(['cerune', 'gui/cerune-gui'].map(name => {
    fs.copyFileSync(path.join(kit, name), path.join(damaged, name));
    return [name, partial.files[name]];
}));
fs.chmodSync(path.join(damaged, 'gui/cerune-gui'), 0o644);
write(path.join(damaged, 'cerune-kit.json'), JSON.stringify(partial));
run(path.join(damaged, 'cerune'), withPath, 1);
fs.accessSync(gui, fs.constants.X_OK);
assert.equal(read(bash), original);

// A blocked login file must leave .bashrc and the working kit unchanged.
fs.renameSync(login, login + '.old');
fs.symlinkSync('.profile.old', login);
run(setup, withPath, 1);
assert.equal(read(bash), original);
assert.equal(read(login), '# login\n');
fs.unlinkSync(login);
fs.linkSync(login + '.old', login);
run(setup, withPath, 1);
fs.unlinkSync(login);
fs.renameSync(login + '.old', login);

run(setup, withPath);
execFileSync(process.execPath, [path.join(__dirname, 'first-project.cjs'),
    cerune, path.join(home, 'first project'), version], {cwd: home, env, stdio: 'inherit', timeout: 120000});
const configured = read(bash);
assert(configured.startsWith(original + '\n'));
assert.equal(fs.statSync(bash).mode & 0o777, 0o640);
assert(!fs.existsSync(path.join(home, '.bash_profile')) && !fs.existsSync(zsh));
run(setup, withPath);
assert.equal(read(bash), configured);
checkPath('/bin/bash', '. "$HOME/.profile"; . "$HOME/.bashrc"; . "$HOME/.profile"');

// Simulate a previous installer with the same receipt schema.
const manifest = path.join(root, 'kit/cerune-kit.json');
const receipt = path.join(root, 'cerune-user.json');
const previous = JSON.parse(read(manifest));
previous.version = '0.0.1';
write(manifest, JSON.stringify(previous));
const record = JSON.parse(read(receipt));
record.manifest_sha256 = createHash('sha256').update(read(manifest)).digest('hex');
write(receipt, JSON.stringify(record));
run(setup, install);
assert.equal(JSON.parse(read(manifest)).version, version);
assert.equal(read(bash), configured);

const extra = path.join(root, 'kit', 'notes');
write(extra, 'keep');
run(setup, remove, 1);
assert.equal(read(extra), 'keep');
fs.unlinkSync(extra);
fs.appendFileSync(gui, 'changed');
run(setup, install, 1);
run(setup, remove, 1);
assert.equal(read(bash), configured);
fs.copyFileSync(path.join(kit, 'gui/cerune-gui'), gui);
const link = fs.readlinkSync(gui);
fs.unlinkSync(gui);
fs.symlinkSync(login, gui);
run(setup, remove, 1);
assert.equal(fs.readlinkSync(gui), login);
fs.unlinkSync(gui);
fs.symlinkSync(link, gui);

write(bash, configured.replace('export PATH=', 'export OLD_PATH='));
run(setup, remove, 1);
assert(read(bash).includes('export OLD_PATH='));
write(bash, configured + other);
env.SHELL = '/bin/zsh';
run(setup, withPath);
assert(read(zsh).includes('export PATH='));
if (fs.existsSync('/bin/zsh')) checkPath('/bin/zsh', '. "$HOME/.zshrc"; . "$HOME/.zshrc"');
run(cerune, remove);
assert(!fs.existsSync(root) && !fs.existsSync(zsh));
assert.equal(read(bash), original + '\n' + other);
assert.equal(read(login), '# login\n');
assert.equal(read(path.join(home, 'existing/notes')), 'mine');
run(setup, remove);
console.log('Verified user install, PATH, upgrade, protected files and uninstall for ' + version);
