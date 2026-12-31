"""Stamp Cargo's version and compile Win32 resources for GNU x64 or MSVC ARM64."""
from pathlib import Path
import struct
import subprocess
import sys
import tomllib

ASSETS = Path(__file__).resolve().parent
ROOT = ASSETS.parent
DIRECTORY_FLAG = 0x80000000
ADDR32NB = 3  # IMAGE_REL_AMD64_ADDR32NB
RESOURCE_TYPES = {3, 14, 16, 24}  # icon, icon group, version, manifest


def pack(fmt, *fields):
    return struct.pack('<' + fmt, *fields)


def aligned(n):
    return (n + 3) & ~3


def compile_templates(stage, version, arm64):
    manifest = (stage / 'BlinkView.manifest').relative_to(ROOT).as_posix()
    for name in ('BlinkView.manifest', 'BlinkView.rc'):
        text = (ASSETS / name).read_text('utf8').replace('@VERSION@', version)
        text = text.replace('@VERSION_TUPLE@', version.replace('.', ',') + ',0')
        text = text.replace('@ARCH@', 'arm64' if arm64 else 'amd64')
        (stage / name).write_text(text.replace('@MANIFEST@', manifest), encoding='utf8')
    rc = ['rc.exe', '/nologo'] if arm64 else [sys.argv[1], 'rc']
    result = (stage if arm64 else ASSETS) / 'BlinkView.res'
    subprocess.run([*rc, '/fo', result, stage / 'BlinkView.rc'], cwd=ROOT, check=True)
    return result.read_bytes()


def resource_tree(data):
    """Parse the numeric resource identifiers emitted by our own templates."""
    tree = {}
    pos = 0
    while pos < len(data):
        size, header, type_tag, kind, name_tag, name = struct.unpack_from('<IIHHHH', data, pos)
        if type_tag != 65535 or name_tag != 65535 or header < 32:
            raise ValueError('Expected numeric type and name identifiers')
        language, = struct.unpack_from('<H', data, pos + 22)
        start = pos + header
        if start + size > len(data):
            raise ValueError('Truncated resource')
        if size:
            tree.setdefault(kind, {}).setdefault(name, {})[language] = data[start:start+size]
        pos = aligned(start + size)
    if set(tree) != RESOURCE_TYPES:
        raise ValueError(f'Unexpected resource types {set(tree)}')
    return tree


def coff(tree):
    """Build a single .rsrc section with one image-relative relocation per payload."""
    section = bytearray()
    entries = []

    def directory(node):
        start = len(section)
        section.extend(pack('IIHHHH', 0, 0, 0, 0, 0, len(node)) + bytes(8*len(node)))
        for j, (key, value) in enumerate(sorted(node.items())):
            if isinstance(value, dict):
                offset = DIRECTORY_FLAG | directory(value)
            else:
                offset = len(section)
                section.extend(bytes(16))
                entries.append((offset, value))
            struct.pack_into('<II', section, start + 16 + j*8, key, offset)
        return start

    directory(tree)
    relocations = bytearray()
    for offset, value in entries:
        struct.pack_into('<IIII', section, offset, len(section), len(value), 0, 0)
        relocations.extend(pack('IIH', offset, 0, ADDR32NB))
        section.extend(value + bytes(aligned(len(value)) - len(value)))

    data_at = 20 + 40  # COFF header and one section header
    reloc_at = data_at + len(section)
    header = pack('HHIIIHH', 0x8664, 1, 0, reloc_at + len(relocations), 1, 0, 0)
    section_header = pack('8sIIIIIIHHI', b'.rsrc', 0, 0, len(section), data_at,
                          reloc_at, 0, len(entries), 0, 0x40300040)
    symbol = pack('8sIhHBB', b'.rsrc', 0, 1, 0, 3, 0)
    return header + section_header + section + relocations + symbol + pack('I', 4)


def main():
    arm64 = sys.argv[1:] == ['--arm64']
    stage = ROOT / ('.local/arm64' if arm64 else '.local')
    stage.mkdir(parents=True, exist_ok=True)
    version = tomllib.loads((ROOT / 'Cargo.toml').read_text('utf8'))['package']['version']
    fields = version.split('.')
    if len(fields) != 3 or not all(n.isdigit() and int(n) < 65536 for n in fields):
        raise ValueError('The Windows version requires three numeric components')
    tree = resource_tree(compile_templates(stage, version, arm64))
    if not arm64:
        (ASSETS / 'ui.o').write_bytes(coff(tree))
    (stage / 'resource-version').write_text(version, encoding='utf8')
    print('Resource object', version)


if __name__ == '__main__':
    main()
