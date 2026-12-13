"""Build the GUI for this Linux or macOS runner and test it after extraction."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def run(*args, **kwargs):
    return subprocess.run(args, check=True, stdout=subprocess.PIPE, **kwargs).stdout


def require(condition, message):
    if not condition:
        raise ValueError(message)


def package(target, unpacked, output):
    host = run('rustc', '-vV').decode().split('host: ')[1].splitlines()[0]
    require(target == host and target in (
        'x86_64-unknown-linux-gnu', 'aarch64-unknown-linux-gnu',
        'x86_64-apple-darwin', 'aarch64-apple-darwin'), 'unexpected GUI runner')
    compilers = [p for p in unpacked.rglob('cerune') if p.is_file()]
    require(len(compilers) == 1, 'expected one unpacked compiler')
    font = (Path('/System/Library/Fonts/Supplemental/Arial.ttf') if sys.platform == 'darwin'
            else Path('/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf'))
    require(font.is_file(), 'missing test font')
    manifest = 'tools/gui/native/Cargo.toml'
    run('cargo', 'build', '--locked', '--features', 'gpu', '--release', '--manifest-path', manifest,
        '--target', target, '--bin', 'cerune-gui')
    metadata = json.loads(run('cargo', 'metadata', '--locked', '--features', 'gpu', '--manifest-path', manifest,
                              '--format-version', '1', '--filter-platform', target))
    program = Path(metadata['target_directory']) / target / 'release' / 'cerune-gui'
    with tempfile.TemporaryDirectory() as scratch:
        root = Path(scratch)
        stage = root / 'stage'
        notices = stage / 'licenses'
        notices.mkdir(parents=True)
        for file in (program, 'LICENSE-MIT', 'LICENSE-APACHE'):
            shutil.copy(file, stage)
        extra = Path('tools/gui/native/licenses')
        index = json.loads((extra / 'index.json').read_text(encoding='utf-8'))
        for dep in metadata['packages']:
            if not dep['source']:
                continue
            folder = Path(dep['manifest_path']).parent
            files = [p for p in folder.iterdir() if p.is_file() and
                     p.name.upper().startswith(('LICENSE', 'COPYING', 'NOTICE'))]
            key = f"{dep['name']}-{dep['version']}"
            if not files and key in index:
                files = [extra / index[key]]
            require(files, f"missing notice for {dep['name']}")
            for file in files:
                shutil.copyfile(file, notices / f"{dep['name']}-{dep['version']}-{file.name}")
        # Only ship files in the candidate commit, including the original LF source bytes.
        names = run('git', 'ls-tree', '-r', '--name-only', '-z', 'HEAD', '--',
                    'examples/gallery').decode().split('\0')
        for name in filter(None, names):
            dest = stage / Path(name).relative_to('examples')
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(run('git', 'show', 'HEAD:' + name))
        output.mkdir()
        archive = output / f'cerune-gui-{target}.tar.gz'
        run('tar', '-czf', archive, '-C', stage, '.')
        digest = hashlib.sha256(archive.read_bytes()).hexdigest()
        checksum = Path(str(archive) + '.sha256')
        checksum.write_text(f'{digest}  {archive.name}\n', encoding='ascii')
        run('shasum' if sys.platform == 'darwin' else 'sha256sum',
            *(['-a', '256'] if sys.platform == 'darwin' else []),
            '-c', checksum.name, cwd=output)
        extracted = root / 'unpacked'
        extracted.mkdir()
        run('tar', '-xzf', archive, '-C', extracted)
        for source in stage.rglob('*'):
            if source.is_file():
                copy = extracted / source.relative_to(stage)
                require(copy.read_bytes() == source.read_bytes(), f'changed file {copy.name}')

        env = os.environ.copy()
        for key in ('DISPLAY', 'WAYLAND_DISPLAY', 'WAYLAND_SOCKET', 'XDG_RUNTIME_DIR'):
            env.pop(key, None)
        reference = None
        for mode in ('quiet', 'trace'):
            settings = root / f'{mode}.json'
            frames = root / mode
            result = subprocess.run([
                './cerune-gui', '--font', font, '--size', '680x620',
                '--replay', 'gallery/studio.txt', '--settings', settings, '--out', frames,
                *(['--observe'] if mode == 'trace' else []),
                '--program', compilers[0], '--', 'run', 'gallery/studio.ceru'
            ], cwd=extracted, env=env, capture_output=True, timeout=90)
            if result.returncode:
                raise RuntimeError(result.stderr.decode(errors='replace'))
            require(not result.stdout and (b'frame 1 commands' in result.stderr) == (mode == 'trace'),
                    'unexpected replay output')
            images = [(frames / f'{name}.png').read_bytes() for name in ('studio', 'night')]
            require(images[0] != images[1], 'theme did not change')
            require(json.loads(settings.read_bytes())['values'] == {'studio.night': 1},
                    'theme was not saved')
            record = images + [settings.read_bytes()]
            require(reference is None or reference == record, 'observation changed replay')
            reference = record
        print(archive.name, digest, 'Studio day/night and settings match')


if __name__ == '__main__':
    package(sys.argv[1], Path(sys.argv[2]).resolve(), Path(sys.argv[3]).resolve())
