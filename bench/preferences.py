"""Exercise settings with a real HWND and a disposable user profile."""
import argparse
import ctypes as c
from ctypes import wintypes as w
from pathlib import Path
import tempfile
import time

from controls import colored, image_ready
from reading import png
from surface import Surface
from window import Window, u


def wheel(v, delta, ctrl=False):
    width, height = v.size
    pt = w.POINT(width//2, height//2)
    assert u.ClientToScreen(w.HWND(v.hwnd), c.byref(pt))
    screen = (pt.x & 65535) | ((pt.y & 65535) << 16)
    v.post(0x20a, ((delta & 65535) << 16) | (8 if ctrl else 0), screen)
    time.sleep(.10)


def click(v, x, y):
    point = x | y << 16
    v.post(0x200, 0, point)
    v.post(0x201, 1, point)
    v.post(0x202, 0, point)
    time.sleep(.08)


def pixels(v):
    time.sleep(.08)
    with Surface(v.size) as dib:
        dib.paint(v)
        return dib.bgra()


def check(exe, folder):
    profile = folder/'profile'
    config = profile/'BlinkView/settings-v1.ini'
    paths = [folder/'1.png', folder/'2.png', folder/'3.png']
    paths[0].write_bytes(colored())
    paths[1].write_bytes(colored())
    paths[2].write_bytes(png(240, 2600, b''.join(
        (b'\0' + bytes([i % 251, 75, 11])*240) for i in range(2600))))

    def open_view(*images, renderer='auto'):
        v = Window(exe, *images, renderer=renderer)
        v.env['LOCALAPPDATA'] = str(profile)
        return v

    with open_view(*paths) as v:
        image_ready(v)
        before = pixels(v)
        v.key('S')
        assert pixels(v) != before
        v.key(39)
        v.key(40)
        v.key(32)
        wheel(v, -120)
        v.key(27)
        assert pixels(v) == before
        assert not profile.exists()
        v.key('S')
        v.key(37)  # system -> English
        for _ in range(3):
            v.key(9)
            v.key(39)
        v.key(13)
        for _ in range(60):
            if config.exists():
                break
            time.sleep(.05)
        expected = 'language=en\nwheel_flips=true\npinned=true\nsharp=true\n'
        assert config.read_text() == expected
        assert list(config.parent.iterdir()) == [config]
    print('Modal keys, wheel suppression, Esc, no implicit writes and explicit save OK')

    with open_view(*paths) as v:
        image_ready(v)
        before = pixels(v)
        time.sleep(2.65)
        assert pixels(v) == before, 'Pinned controls disappeared'
        wheel(v, -60)
        assert v.title.startswith('1.png')
        wheel(v, -60)
        v.wait('image', index=2)
        wheel(v, 120)
        v.wait('image', index=1)
        wheel(v, 240, ctrl=True)
        assert v.title.startswith('1.png') and pixels(v) != before
        v.key(35)
        v.wait('image', index=3)
        v.key('W')
        before = pixels(v)
        wheel(v, 120)
        assert v.title.startswith('3.png')
        wheel(v, -120)
        assert v.title.startswith('3.png') and pixels(v) != before
    print('Restart, pinned controls, high-resolution wheel, Ctrl+wheel and reader priority OK')

    with open_view(paths[0], renderer='d2d') as v:
        image_ready(v)
        dpi = u.GetDpiForWindow(w.HWND(v.hwnd))
        def dp(n):
            return (n*dpi+48)//96
        assert u.SetWindowPos(w.HWND(v.hwnd), None, 0, 0, dp(380), dp(270), 0x16)
        v.sync()
        width, height = v.size
        v.key('S')
        time.sleep(.10)
        click(v, dp(55), height-dp(36))  # defaults
        click(v, width-dp(155), height-dp(36))  # cancel
        assert config.read_text() == expected
        v.key('S')
        time.sleep(.10)
        click(v, dp(55), height-dp(36))
        click(v, width-dp(55), height-dp(36))  # save
        assert config.read_text() == 'language=system\nwheel_flips=false\npinned=false\nsharp=false\n'
    print('Minimum window, click defaults, cancel and replace existing settings OK')

    config.write_bytes(b'\xff'*4096)
    with open_view(*paths) as v:
        image_ready(v)
        before = pixels(v)
        wheel(v, -120)
        assert v.title.startswith('1.png') and pixels(v) != before
        assert config.stat().st_size == 4096
    config.unlink()
    config.mkdir()
    with open_view(*paths) as v:
        image_ready(v)
        v.key('S')
        before = pixels(v)
        v.key(13)
        assert pixels(v) != before
        v.key(27)
        v.key(39)
        v.wait('image', index=2)
        assert list(config.parent.iterdir()) == [config]
    print('Damaged settings ignored, write failure stays recoverable, temporary files removed OK')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('exe')
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix='BlinkView-Preferences-') as tmp:
        check(args.exe, Path(tmp))
