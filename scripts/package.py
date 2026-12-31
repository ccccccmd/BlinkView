"""Assemble the portable Windows package offline from the tested executable and notices."""
import argparse
import ctypes
from ctypes import wintypes as win
import hashlib
import io
import json
from pathlib import Path
import re
import struct
import subprocess
import tarfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
RUST_NOTICES = ('LICENSE-MIT', 'LICENSE-APACHE', 'COPYRIGHT')


TARGETS = {'x64': ('x86_64-pc-windows-gnu', 0x8664), 'arm64': ('aarch64-pc-windows-msvc', 0xaa64)}


def check_image(path, data, version, arch='x64'):
    """Require the intended Windows GUI executable stamped with the Cargo version."""
    normalized = data.lower().replace(b'\\', b'/')
    if b':/users/' in normalized or ':/users/'.encode('utf-16le') in normalized:
        raise ValueError('Local profile path in executable. Rebuild with scripts/reproduce.ps1.')
    pe = struct.unpack_from('<I', data, 60)[0]
    if (data[:2] != b'MZ' or data[pe:pe+4] != b'PE\0\0'
            or struct.unpack_from('<H', data, pe+4)[0] != TARGETS[arch][1]
            or struct.unpack_from('<H', data, pe+24)[0] != 0x20b
            or struct.unpack_from('<H', data, pe+24+68)[0] != 2):
        raise ValueError(f'Expected a Windows {arch} GUI executable')
    dll = ctypes.WinDLL('version')
    name = str(path.resolve())
    size = dll.GetFileVersionInfoSizeW(name, None)
    info = ctypes.create_string_buffer(size)
    value = ctypes.c_void_p()
    length = win.UINT()
    if (not size or not dll.GetFileVersionInfoW(name, 0, size, info)
            or not dll.VerQueryValueW(info, '\\', ctypes.byref(value), ctypes.byref(length))
            or length.value < 16):
        raise ValueError('Missing Win32 fixed version block')
    signature, _, high, low = struct.unpack('<IIII', ctypes.string_at(value, 16))
    expected = tuple(map(int, version.split('.'))) + (0,)
    if signature != 0xfeef04bd or (high >> 16, high & 65535, low >> 16, low & 65535) != expected:
        raise ValueError(f'File version does not match Cargo {version}')


def rust_notices(source, arch='x64'):
    if source.is_dir():
        return {key: (source/key).read_bytes() for key in RUST_NOTICES}
    parts = {}
    # Read only the top-level notices from the official target tarball.
    with tarfile.open(source, 'r|xz') as archive:
        for member in archive:
            directory, sep, key = member.name.partition('/')
            if (member.isfile() and sep and key in RUST_NOTICES
                    and directory.startswith('rust-std-')
                    and directory.endswith('-' + TARGETS[arch][0])):
                parts[key] = archive.extractfile(member).read()
    if parts.keys() != set(RUST_NOTICES):
        raise ValueError('Incomplete Rust standard library notices')
    return parts


def dependency_files():
    metadata = json.loads(subprocess.check_output(
        ['cargo', 'metadata', '--format-version', '1', '--locked', '--offline'], cwd=ROOT))
    packages = sorted(metadata['packages'], key=lambda p: (p['name'], p['version']))
    index = []
    files = {}
    for package in packages:
        if package['id'] == metadata['resolve']['root']:
            continue
        name, version = package['name'], package['version']
        base = Path(package['manifest_path']).parent
        terms = package['license'] or ''
        if 'MIT' not in terms:
            raise ValueError(f'Review the license for {name} {version}')
        prefix = f'licenses/crates/{name}-{version}/'
        index.append(f'{name} {version}    {terms}')
        if name == 'libwebp-sys' and version == '0.14.5':
            # This crate declares MIT but omits its own text. Use the unmodified
            # generic MIT grant shipped in quote and credit the manifest authors.
            quote = next(p for p in packages if p['name'] == 'quote')
            grant = (Path(quote['manifest_path']).parent/'LICENSE-MIT').read_bytes()
            if not grant.startswith(b'Permission is hereby granted'):
                raise ValueError('Check the MIT text before repackaging')
            authors = ', '.join(a.split('<')[0].strip() for a in package['authors'])
            files[prefix+'MIT.txt'] = f'MIT License\n\nAuthors: {authors}\n\n'.encode() + grant
            for key in ('COPYING', 'PATENTS'):
                files['licenses/libwebp/'+key] = (base/'vendor'/key).read_bytes()
        else:
            files[prefix+'MIT.txt'] = (base/'LICENSE-MIT').read_bytes()
        if 'Unicode-3.0' in terms:
            files[prefix+'UNICODE.txt'] = (base/'LICENSE-UNICODE').read_bytes()
    if 'licenses/libwebp/COPYING' not in files:
        raise ValueError('Missing bundled WebP notice')
    files['licenses/dependencies.txt'] = ('\n'.join(index)+'\n').encode()
    for key in ('LICENSE.md', 'README.ijg'):
        files['licenses/libjpeg-turbo/'+key] = (ROOT/'third_party/libjpeg-turbo'/key).read_bytes()
    return files


def make_zip(files):
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, 'w') as archive:
        for key, data in sorted(files.items()):
            if not data:
                raise ValueError(f'Empty package entry {key}')
            item = zipfile.ZipInfo(key, (2000, 1, 1, 0, 0, 0))
            archive.writestr(item, data, zipfile.ZIP_DEFLATED, compresslevel=9)
    with zipfile.ZipFile(buffer) as archive:
        if archive.testzip() or any(archive.read(k) != v for k, v in files.items()):
            raise ValueError('ZIP byte verification failed')
    return buffer.getvalue()


def guide(filename, version):
    readme = (ROOT / filename).read_text('utf-8')
    _, start, body = readme.partition('<!-- guide -->')
    body, end, _ = body.partition('<!-- /guide -->')
    if not start or not end or not body.strip():
        raise ValueError(f'Missing user guide in {filename}')
    body = re.sub(r'^## (.*)$', r'\1', body.strip(), flags=re.M)
    body = re.sub(r'^\| [^\n]*\n\| --- \| --- \|\n', '', body, flags=re.M)
    body = re.sub(r'^\| (.*?) \| (.*?) \|$', r'    \1    \2', body, flags=re.M)
    text = f'BlinkView v{version}\n\n' + body.replace(chr(96), '')
    text += '\n\nApache 2.0 · LICENSE · NOTICE · THIRD-PARTY.md · licenses/\n'
    text += 'This software is based in part on the work of the Independent JPEG Group.\n'
    return text.replace('\n', '\r\n').encode('utf-8-sig')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--arch', choices=TARGETS, default='x64')
    parser.add_argument('--exe', type=Path, required=True)
    parser.add_argument('--rust-notices', type=Path, required=True)
    parser.add_argument('--out', type=Path, default=ROOT/'dist')
    args = parser.parse_args()
    version = tomllib.loads((ROOT/'Cargo.toml').read_text('utf-8'))['package']['version']
    data = args.exe.read_bytes()
    check_image(args.exe, data, version, args.arch)
    files = dependency_files()
    files.update({'licenses/rust/'+k: v for k, v in rust_notices(args.rust_notices, args.arch).items()})
    files['BlinkView.exe'] = data
    for name in ('LICENSE', 'NOTICE', 'THIRD-PARTY.md'):
        files[name] = (ROOT / name).read_text('utf-8').encode('utf-8')
    files['Guide.txt'] = guide('README.md', version)
    files['使用说明.txt'] = guide('README.zh-CN.md', version)
    result = make_zip(files)
    args.out.mkdir(parents=True, exist_ok=True)
    path = args.out/f'BlinkView-v{version}-win-{args.arch}.zip'
    if path.exists() and path.read_bytes() != result:
        raise FileExistsError(f'Release exists with different bytes. Choose another --out: {path}')
    if not path.exists():
        path.write_bytes(result)
    print(f'{path.name}  {len(files)} files  {len(result)} bytes')
    print('ZIP', hashlib.sha256(result).hexdigest())
    print('EXE', hashlib.sha256(data).hexdigest())


if __name__ == '__main__':
    main()
