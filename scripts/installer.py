"""Build a bilingual Windows installer from the exact portable release."""
import argparse
import hashlib
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import tomllib
import zipfile

from package import ROOT, TARGETS, check_image

SOURCES = Path(__file__).resolve().parent / 'installer'
VERSION = tomllib.loads((ROOT / 'Cargo.toml').read_text('utf-8'))['package']['version']
FIXED = {'BlinkView.exe', 'LICENSE', 'NOTICE', 'THIRD-PARTY.md', 'Guide.txt', '使用说明.txt',
         'licenses/dependencies.txt',
         'licenses/libjpeg-turbo/LICENSE.md', 'licenses/libjpeg-turbo/README.ijg',
         'licenses/libwebp/COPYING', 'licenses/libwebp/PATENTS', 'licenses/rust/LICENSE-MIT',
         'licenses/rust/LICENSE-APACHE', 'licenses/rust/COPYRIGHT'}


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def unpack(package, expected, dest, arch='x64'):
    """Only trusted, known filenames may become NSIS directives."""
    if digest(package) != expected.lower():
        raise ValueError('Portable package SHA-256 mismatch')
    names = set(FIXED)
    for crate in tomllib.loads((ROOT / 'Cargo.lock').read_text('utf-8'))['package']:
        if 'source' not in crate:
            continue
        part = f"{crate['name']}-{crate['version']}"
        if not re.fullmatch(r'[a-zA-Z0-9_.+-]+', part):
            raise ValueError('Unsafe package name')
        names.add(f'licenses/crates/{part}/MIT.txt')
        if crate['name'] == 'unicode-ident':
            names.add(f'licenses/crates/{part}/UNICODE.txt')
    with zipfile.ZipFile(package) as z:
        if set(z.namelist()) != names or len(z.namelist()) != len(names):
            raise ValueError('Unexpected, duplicate or missing payload file')
        if sum(f.file_size for f in z.infolist()) > 32 * 1024 * 1024:
            raise ValueError('Unexpected payload size')
        for name in sorted(names):
            path = dest / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(z.read(name))
    exe = dest / 'BlinkView.exe'
    check_image(exe, exe.read_bytes(), VERSION, arch)
    return sorted(Path(name) for name in names)


def payload_script(paths):
    """Install the viewer first. On removal delete only specific payload files."""
    files = ['!macro InstallPayload']
    remove = ['!macro RemoveDocuments']
    folders = set()
    last = None
    for p in sorted(paths, key=lambda p: (p.name != 'BlinkView.exe', p.parts)):
        if p.parent != last:
            last = p.parent
            files.append(f'  SetOutPath "{Path("$INSTDIR") / last}"')
        files.append(f'  File "payload\\{p}"')
        if p.name != 'BlinkView.exe':
            remove.append(f'  Delete "$INSTDIR\\{p}"')
        folders.update(f for f in p.parents if f.parts)
    for folder in sorted(folders, key=lambda f: (-len(f.parts), f.parts)):
        remove.append(f'  RMDir "$INSTDIR\\{folder}"')
    return '\n'.join(files + ['!macroend', ''] + remove + ['!macroend', ''])


def compile_setup(package, expected, compiler, out, *, test_id=None):
    compiler = shutil.which(str(compiler))
    if not compiler:
        raise FileNotFoundError('NSIS 3.13 makensis.exe is required')
    compiler = str(Path(compiler).resolve())
    version = subprocess.check_output([compiler, '/VERSION']).decode().strip()
    if version != 'v3.13':
        raise ValueError(f'Expected NSIS 3.13, found {version}')
    out.mkdir(exist_ok=True, parents=True)
    arch = next((a for a in TARGETS if package.name == f'BlinkView-v{VERSION}-win-{a}.zip'), None)
    if not arch:
        raise ValueError('Expected a versioned x64 or arm64 portable package')
    name = f'BlinkView-v{VERSION}-win-{arch}-Setup.exe'
    output = out / name
    if test_id is not None:
        if not re.fullmatch('[a-f0-9]{32}', test_id):
            raise ValueError('Invalid isolated test identifier')
        output = out / 'TestSetup.exe'
    with tempfile.TemporaryDirectory(prefix='nsis-', dir=out) as folder:
        build = Path(folder)
        paths = unpack(package, expected, build / 'payload', arch)
        for f in SOURCES.iterdir():
            if f.suffix in ('.nsi', '.nsh'):
                (build / f.name).write_text(f.read_text('utf-8'), encoding='utf-8-sig')
        shutil.copyfile(ROOT / 'assets' / 'BlinkView.ico', build / 'BlinkView.ico')
        (build / 'payload.nsh').write_text(payload_script(paths), encoding='utf-8-sig')
        args = [compiler, '/V2', '/WX', '/NOCONFIG', f'/DVERSION={VERSION}', f'/DARCH={arch}']
        if test_id is not None:
            args.append(f'/DTEST_CASE={test_id}')
        subprocess.run([*args, 'setup.nsi'], cwd=build, check=True)
        built = build / name
        if output.exists():
            if digest(output) != digest(built):
                raise FileExistsError(f'Different existing setup file. Select another --out: {output}')
        else:
            built.rename(output)
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--package', type=Path, required=True)
    parser.add_argument('--sha256', required=True, help='Expected portable ZIP SHA-256')
    parser.add_argument('--makensis', default='makensis.exe')
    parser.add_argument('--out', type=Path, default=ROOT / 'dist')
    args = parser.parse_args()
    result = compile_setup(args.package, args.sha256, args.makensis, args.out)
    print(f'{result.name}  {result.stat().st_size} bytes')
    print(digest(result), result.name)


if __name__ == '__main__':
    main()
