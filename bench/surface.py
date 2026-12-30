"""Print the complete client area to an external 32-bit DIB, even off screen."""
from ctypes import byref, c_void_p, string_at, WinDLL, wintypes as w
import struct
from window import u, qpc

g = WinDLL("gdi32")
g.CreateCompatibleDC.restype = w.HDC
g.CreateDIBSection.restype = w.HBITMAP
g.SelectObject.restype = w.HGDIOBJ


class Surface:
    def __init__(self, size):
        self.width, self.height = size
        self.dc = w.HDC(g.CreateCompatibleDC(None))
        self.pixels = c_void_p()
        header = struct.pack('<IiiHHIIiiII', 40, self.width, -self.height, 1, 32, 0, 0, 0, 0, 0, 0)
        self.bitmap = w.HBITMAP(g.CreateDIBSection(self.dc, header, 0, byref(self.pixels), None, 0))
        if not self.pixels.value:
            g.DeleteDC(self.dc)
            raise RuntimeError('CreateDIBSection')
        self.old = w.HGDIOBJ(g.SelectObject(self.dc, self.bitmap))

    def __enter__(self):
        return self

    def __exit__(self, *_):
        g.SelectObject(self.dc, self.old)
        g.DeleteObject(self.bitmap)
        g.DeleteDC(self.dc)

    def paint(self, viewer):
        if not u.PrintWindow(w.HWND(viewer.hwnd), self.dc, 1):
            raise RuntimeError('PrintWindow')
        g.GdiFlush()
        return qpc()

    def bgra(self):
        return string_at(self.pixels, 4 * self.width * self.height)

    def rgb(self, x, y):
        assert 0 <= x < self.width and 0 <= y < self.height
        return string_at(self.pixels.value + 4 * (y*self.width+x), 3)[::-1]
