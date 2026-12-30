"""Stamp Cargo's version, compile Win32 resources and wrap them in an AMD64 COFF object."""
from pathlib import Path
import struct
import subprocess
import sys
import tomllib

ASSETS = Path(__file__).resolve().parent
ROOT = ASSETS.parent
STAGING = ROOT / '.local'
DIRECTORY_FLAG = 0x80000000
ADDR32NB = 3  # IMAGE_REL_AMD64_ADDR32NB
RESOURCE_TYPES = {3, 14, 16, 24}  # icon, icon group, version, manifest


def pack(fmt, *fields):
    return struct.pack('<' + fmt, *fields)


def aligned(n):
    return (n + 3) & ~3


def compile_templates(zig, version):
    for name in ('BlinkView.manifest', 'BlinkView.rc'):
        text = (ASSETS / name).read_text('utf8').replace('@VERSION@', version)
        value = version.replace('.', ',') + ',0'
        (STAGING / name).write_text(text.replace('@VERSION_TUPLE@', value), encoding='utf8')
    subprocess.run([zig, 'rc', '/fo', 'assets/BlinkView.res', '.local/BlinkView.rc'],
                   cwd=ROOT, check=True)
    return (ASSETS / 'BlinkView.res').read_bytes()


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
    STAGING.mkdir(exist_ok=True)
    version = tomllib.loads((ROOT / 'Cargo.toml').read_text('utf8'))['package']['version']
    fields = version.split('.')
    if len(fields) != 3 or not all(n.isdigit() and int(n) < 65536 for n in fields):
        raise ValueError('The Windows version requires three numeric components')
    tree = resource_tree(compile_templates(sys.argv[1], version))
    (ASSETS / 'ui.o').write_bytes(coff(tree))
    (STAGING / 'resource-version').write_text(version, encoding='utf8')
    print('Resource object', version)


if __name__ == '__main__':
    main()
