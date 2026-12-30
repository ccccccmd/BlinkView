"""Verify orientation, minimap dragging, exact bottom rows and idle controls on a real HWND."""
import argparse
from ctypes import wintypes as w
from pathlib import Path
import struct
import tempfile
import time
import zlib

from controls import image_ready, grab
from smoke import chunk
from surface import Surface
from window import Window, run_benchmark, u


def png(width, height, rows, exif=b''):
    header = struct.pack('>IIBBBBB', width, height, 8, 2, 0, 0, 0)
    payload = chunk(b'IHDR', header)
    if exif:
        payload += chunk(b'eXIf', exif)
    return b'\x89PNG\r\n\x1a\n' + payload + chunk(b'IDAT', zlib.compress(rows, 2)) + chunk(b'IEND', b'')


def check_exif(exe, folder):
    colors = [(213, 12, 115), (10, 141, 160), (32, 82, 205), (20, 200, 96)]
    def half(left, right):
        return (b'\0' + bytes(colors[left])*90 + bytes(colors[right])*90)*60

    rows = half(0, 1) + half(2, 3)
    orders = ['0123', '1032', '3210', '2301', '0213', '2031', '3120', '1302']
    for tag, order in enumerate(orders, 1):
        path = folder / f'orientation-{tag}.png'
        tiff = b'II' + struct.pack('<HIHHHIHHI', 42, 8, 1, 274, 3, 1, tag, 0, 0)
        path.write_bytes(png(180, 120, rows, tiff))
        with Window(exe, path) as viewer:
            image_ready(viewer)
            with Surface(viewer.size) as dib:
                assert grab(viewer, dib) == [colors[int(n)] for n in order], tag
    print('all eight EXIF orientations verified on window pixels')


def check_reader(exe, folder):
    top = bytes((207, 68, 89))
    middle = bytes((42, 145, 154))
    last = bytes((255, 195, 73))
    def stripe(color, count):
        return (b'\0' + color*560)*count

    path = folder / '01 页首与末行.png'
    path.write_bytes(png(560, 5600, stripe(top, 600)+stripe(middle, 4999)+stripe(last, 1)))
    (folder / '02 不该跳到这里.png').write_bytes(png(4, 4, (b'\0' + middle*4)*4))
    with Window(exe, path) as viewer:
        image_ready(viewer)
        dpi = u.GetDpiForWindow(w.HWND(viewer.hwnd))
        def dp(n):
            return (n*dpi+48)//96

        width, height = viewer.size
        assert width >= dp(765) and height > dp(345), 'Run the map check on a wide desktop'
        header = dp(46)
        sidebar = dp(202)
        center = (width-sidebar)//2
        first_event = len(viewer.events)
        viewer.key('W')
        detail = viewer.wait('detail')
        if Window.desktop and not detail.gpu:
            if not any(e.stage == 'map_text' for e in viewer.events[first_event:]):
                viewer.wait('map_text')
        with Surface(viewer.size) as dib:
            dib.paint(viewer)
            assert dib.rgb(center, header+3) == top
            map_x = width - sidebar//2
            start = header + dp(53)
            end = start + height - header - dp(123) - 1
            viewer.post(0x201, 1, map_x | ((start+2) << 16))
            viewer.post(0x200, 1, map_x | (end << 16))
            viewer.post(0x202, 0, map_x | (end << 16))
            viewer.wait('detail')
            dib.paint(viewer)
            assert dib.rgb(center, height-1) == last, dib.rgb(center, height-1)
            viewer.key(34, 4)
            viewer.key(40, 6)
            time.sleep(.25)
            dib.paint(viewer)
            assert viewer.title.startswith(path.name)
            assert dib.rgb(center, height-1) == last
            viewer.key('I')
            time.sleep(.3)
            dib.paint(viewer)
            assert dib.rgb(width//2, height-1) == last
            viewer.key('I')
            time.sleep(.25)
            viewer.key(36)
            time.sleep(.3)
            dib.paint(viewer)
            assert dib.rgb(center, header+3) == top
            assert viewer.title.startswith(path.name)
    print('W, drag map, exact last row, PgDn and Down stop, map toggle and Home OK')


def check_idle(exe, folder):
    path = folder / 'idle.png'
    path.write_bytes(png(8, 8, (b'\0' + bytes([65, 125, 210])*8)*8))
    with Window(exe, path) as viewer:
        image_ready(viewer)
        with Surface(viewer.size) as dib:
            dib.paint(viewer)
            initial = dib.bgra()
            time.sleep(2.65)
            dib.paint(viewer)
            assert initial != dib.bgra(), 'Toolbar did not auto-hide'
            viewer.post(0x200, 0, 100 | (150 << 16))
            time.sleep(.2)
            dib.paint(viewer)
            assert initial == dib.bgra(), 'Moving the pointer did not restore the toolbar'
    print('toolbar auto-hide and mouse wake verified pixel for pixel')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('exe')
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix='BlinkView-Reading-') as tmp:
        check_exif(args.exe, Path(tmp))
        check_reader(args.exe, Path(tmp))
        check_idle(args.exe, Path(tmp))


if __name__ == '__main__':
    run_benchmark(main)
