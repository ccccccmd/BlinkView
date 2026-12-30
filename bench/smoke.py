"""End-to-end checks for the native viewer. No user files, default apps or clipboard are changed."""
import argparse
from ctypes import wintypes as w
from hashlib import sha256
from pathlib import Path
import struct
import tempfile
import time
import zlib

from surface import Surface
from window import Window, u


def chunk(kind, data):
    return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind+data))


def sample(number):
    head = struct.pack('>IIBBBBB', 384, 250, 8, 2, 0, 0, 0)
    row = b'\0' + bytes([number, 110, 183])*384
    return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', head) +
            chunk(b'IDAT', zlib.compress(row * 250)) + chunk(b'IEND', b''))


def test_album(exe, folder, mode):
    data = {}
    for n in range(1, 71):
        fp = folder / f'海边 {n}.PNG'
        data[fp] = sha256(sample(n)).digest()
        fp.write_bytes(sample(n))
    (folder/'海边 2.txt').write_text('ignore me')
    (folder/'海边 71.jpg').write_bytes(b'\xff\xd8\xff\xe0')
    (folder/'nested.png').mkdir()
    with Window(exe, next(iter(data)), renderer=mode) as v:
        v.wait('image')
        v.wait('directory')
        with Surface(v.size) as dib:
            def check(n):
                assert v.title.startswith(f'海边 {n}.PNG '), v.title
                dib.paint(v)
                actual = dib.rgb(dib.width // 2, dib.height // 2)
                assert actual == bytes([n, 110, 183]), (n, actual)
            check(1)
            v.key(39, 50)
            v.key(37, 3)
            v.wait('image', index=48)
            time.sleep(.25)
            check(48)
            v.key(35)
            v.wait('error', index=71)
            v.key(37)
            v.wait('image', index=70)
            check(70)
            v.key(36)
            v.wait('image', index=1)
            check(1)
            v.key('G')
            time.sleep(.45)
            dpi = u.GetDpiForWindow(w.HWND(v.hwnd))
            dp = lambda x: (x*dpi+48)//96
            slots = (dib.width-dp(105))//dp(92)
            if slots >= 2 and dib.height >= dp(330):
                x = (dib.width - slots*dp(92))//2 + dp(92)*3//2
                point = x | ((dib.height-dp(44)) << 16)
                v.post(0x201, 1, point)
                v.post(0x202, 0, point)
                v.wait('image', index=2)
                check(2)
            v.key('G')
            v.key('R')
            v.wait('image')
            v.key('I')
            v.key('I')
            v.key(112)
            v.key(27)
            v.key('0')
            v.key('1')
            v.key('P')
            time.sleep(.25)
            v.sync()
            dib.paint(v)
            assert dib.rgb(dib.width//2, dib.height//2)[1:] == bytes([110, 183])
            assert all(e.cache <= 32 << 20 for e in v.events)
    for f, digest in data.items():
        assert sha256(f.read_bytes()).digest() == digest
    print(f'{mode}: natural order, burst, final pixels, recovery, filmstrip, rotate, help, read-only OK')


def test_large(exe, path, mode):
    with Window(exe, path / 'lake-24MP.jpg', renderer=mode) as v:
        preview = v.wait('preview')
        final = v.wait('image')
        assert preview.tick < final.tick
        v.key('1')
        detail = v.wait('detail')
        assert detail.cache <= 32 << 20
        v.key('0')
        v.key('R')
        v.wait('image')
        print(f'{mode}: progressive, zoom, rotate OK gpu={detail.gpu}')
    with Window(exe, path / 'scroll.png', renderer=mode) as v:
        v.wait('image')
        v.key('W')
        top = v.wait('detail')
        with Surface(v.size) as dib:
            dib.paint(v)
            first = sha256(dib.bgra()).digest()
            v.key(35)
            bottom = v.wait('detail')
            assert bottom.tick > top.tick
            dib.paint(v)
            assert first != sha256(dib.bgra()).digest()
            v.key(34)
            v.key(36)
            v.wait('detail')
            assert v.title.startswith('scroll.png')
            v.key('W')
        print(f'{mode}: reader detail at top, bottom and home OK')
    with Window(exe, path / 'lake-24MP.jpg', renderer=mode) as v:
        v.wait('preview')
        start = time.monotonic()
        v.close()
        elapsed = time.monotonic()-start
        assert elapsed < 2, elapsed
        print(f'{mode}: close during load {elapsed*1000:.1f} ms')


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('exe')
    p.add_argument('--samples', type=Path, default=Path('tests/samples'))
    p.add_argument('--renderer', default='auto,gdi')
    args = p.parse_args()
    for renderer in args.renderer.split(','):
        with tempfile.TemporaryDirectory(prefix='BlinkView-') as folder:
            test_album(args.exe, Path(folder), renderer)
        test_large(args.exe, args.samples, renderer)
