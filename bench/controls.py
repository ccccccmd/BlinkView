"""Check real window pixels, deep Unicode paths and selection semantics."""
import argparse
import ctypes as c
from ctypes import wintypes as w
from pathlib import Path
import shutil
import struct
import tempfile
import time
import zlib
from window import Window, u
from surface import Surface
from smoke import chunk, sample


def image_ready(viewer):
    event = viewer.wait('image', 'error')
    assert event.stage == 'image', viewer.title
    if not any(e.stage == 'directory' for e in viewer.events):
        viewer.wait('directory')


def colored():
    head = struct.pack('>IIBBBBB', 180, 120, 8, 6, 0, 0, 0)
    tl, tr = (210, 48, 92, 255), (12, 145, 171, 255)
    bl, br = (16, 75, 250, 255), (0, 0, 0, 0)
    def row(a, b):
        return (b'\0' + bytes(a)*90 + bytes(b)*90)*60
    return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', head) +
            chunk(b'IDAT', zlib.compress(row(tl, tr)+row(bl, br))) + chunk(b'IEND', b''))


def grab(v, dib):
    v.sync()
    dib.paint(v)
    dpi = u.GetDpiForWindow(w.HWND(v.hwnd))
    x = dib.width//2
    y = (dib.height + (dpi*46+48)//96)//2
    return [tuple(dib.rgb(x+dx, y+dy)) for dx, dy in [(-32,-32),(32,-32),(-32,32),(32,32)]]


def test_transforms(exe, folder):
    path = folder/'有空格 & 透明 🎨.png'
    data = colored()
    path.write_bytes(data)
    with Window(exe, path) as v:
        image_ready(v)
        with Surface(v.size) as dib:
            colors = grab(v, dib)
            assert colors[:3] == [(210,48,92), (12,145,171), (16,75,250)], colors
            assert colors[3] in [(49,49,49),(61,61,61)], colors
            for _ in range(4):
                v.key('R')
                v.wait('image')
                expected = [colors[i] for i in [2,0,3,1]]
                colors = grab(v, dib)
                assert colors == expected, (colors, expected)
            before = dib.bgra()
            screen = w.POINT(dib.width//2, dib.height//2)
            u.ClientToScreen(w.HWND(v.hwnd), c.byref(screen))
            packed = (screen.x & 65535) | ((screen.y & 65535)<<16)
            v.post(0x20a, 240 << 16, packed)
            time.sleep(.12)
            dib.paint(v)
            assert before != dib.bgra()
            v.key('0')
            time.sleep(.12)
            assert grab(v, dib) == colors
            v.post(0x20a, 240 << 16, packed)
            time.sleep(.12)
            center = (dib.width//2) | ((dib.height//2)<<16)
            v.post(0x203, 1, center)
            v.post(0x202, 0, center)
            time.sleep(.12)
            assert grab(v, dib) == colors
        for width, height in [(560, 430), (1080, 760), (1560, 840)]:
            assert u.SetWindowPos(w.HWND(v.hwnd), None, 0, 0, width, height, 0x16)
            v.sync()
            with Surface(v.size) as dib:
                assert grab(v, dib) == colors
        v.key(27)
        assert v.proc.wait(3) == 0
    assert path.read_bytes() == data
    print('alpha, orientation x4, wheel, fit, three sizes, Esc, source bytes OK')


def test_album_cache(exe, folder):
    # Duplicate names must keep distinct pixels through cache hits and F5.
    photos = []
    for i in (31, 99):
        path = folder / str(i) / 'same.png'
        path.parent.mkdir()
        path.write_bytes(sample(i))
        photos.append(path)
    with Window(exe, *photos) as v, Surface(v.size) as dib:
        image_ready(v)
        initial = next(e.index for e in v.events if e.stage == 'directory')
        assert grab(v, dib)[0][0] == 31
        for _ in range(2):
            for index, red in [(3-initial, 99), (initial, 31)]:
                v.key(39 if index == 2 else 37)
                v.wait('image', index=index)
                assert grab(v, dib)[0][0] == red
        photos[0].write_bytes(sample(73))
        v.key(116)
        v.wait('image', index=initial)
        assert grab(v, dib)[0][0] == 73

    # Cross the frame-count cap in both directions, including cache misses.
    album = folder / 'long'
    album.mkdir()
    for i in range(1, 26):
        (album/f'{i}.png').write_bytes(sample(i))
    with Window(exe, album/'1.png') as v, Surface(v.size) as dib:
        image_ready(v)
        for key, sequence in [(39, range(2, 26)), (37, range(24, 0, -1))]:
            for index in sequence:
                v.key(key)
                v.wait('image', index=index)
                assert v.title.startswith(f'{index}.png ')
                assert grab(v, dib)[0][0] == index
    print('same names in different folders, F5, 25-image reversal past cache limit OK')


def test_paths(exe, folder, samples):
    deep = folder
    while len(str(deep)) < 300:
        deep /= '中文目录带空格测试图片'
    deep.mkdir(parents=True)
    for name in ['icon.png', 'lake-24MP-seq.jpg', 'road.webp']:
        dest = deep/('很长的路径-'+name)
        shutil.copyfile(samples/name, dest)
        with Window(exe, dest) as v:
            image_ready(v)
            assert v.title.startswith(dest.name)
    print(f'Unicode paths over {len(str(deep))} characters OK')
    paths = []
    for i in [1,2,3,10]:
        p = folder/f'album {i}.png'
        p.write_bytes(sample(i))
        paths.append(p)
    with Window(exe, paths[2], paths[0], paths[3]) as v:
        image_ready(v)
        assert v.title.startswith('album 3.png')
        v.key(37)
        v.wait('image', index=1)
        assert v.title.startswith('album 1.png')
        # Windows replaces the second press by WM_LBUTTONDBLCLK.
        dpi = u.GetDpiForWindow(w.HWND(v.hwnd))
        width, height = v.size
        x = width - (37*dpi+48)//96
        y = (height + (46*dpi+48)//96)//2
        point = x | (y << 16)
        for event in [0x201, 0x202, 0x203, 0x202]:
            v.post(event, int(event != 0x202), point)
        v.wait('image', index=3)
        assert v.title.startswith('album 10.png')
        v.key(116)
        v.wait('image', index=3)
        v.key(37, 2)
        v.wait('image', index=1)
        assert v.title.startswith('album 1.png')
    print('explicit selection, natural order, rapid double-click on Next and canvas OK')
    damaged = folder/'bad.webp'
    damaged.write_bytes(b'RIFF\x70\0\0\0WEBPVP8L' + b'\0'*16)
    with Window(exe, damaged) as v:
        v.wait('error')
        damaged.write_bytes(sample(18))
        v.key(116)
        v.wait('image')
        assert v.title.startswith(damaged.name)
    print('damaged WebP, F5 repair and file signature detection OK')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('exe')
    parser.add_argument('--samples', type=Path, default=Path('tests/samples'))
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix='BlinkView-Controls-') as root:
        test_transforms(args.exe, Path(root))
        test_paths(args.exe, Path(root), args.samples)
        test_album_cache(args.exe, Path(root))
