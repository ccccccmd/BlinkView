"""Small Win32 test driver for our own real, off-screen viewer process."""
import ctypes as c
from ctypes import wintypes as w
import os
from pathlib import Path
import queue
import subprocess
import tempfile
import threading
import time
from typing import NamedTuple

u = c.WinDLL('user32', use_last_error=True)
k = c.WinDLL('kernel32')
u.SetProcessDpiAwarenessContext(c.c_void_p(-4))
u.FindWindowExW.restype = w.HWND
u.FindWindowExW.argtypes = [w.HWND, w.HWND, w.LPCWSTR, w.LPCWSTR]
u.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
u.SendMessageTimeoutW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM, w.UINT, w.UINT, c.c_void_p]


def qpc():
    tick = c.c_int64()
    k.QueryPerformanceCounter(c.byref(tick))
    return tick.value


class Event(NamedTuple):
    stage: str
    index: int
    entry_us: int
    request_us: int
    private: int
    peak_private: int
    working: int
    peak_working: int
    cache: int
    tick: int
    hz: int
    gpu: int

    def since(self, start):
        return 1000 * (self.tick - start) / self.hz


def locate(pid):
    hwnd = None
    child_pid = w.DWORD()
    while True:
        hwnd = u.FindWindowExW(None, hwnd, 'BlinkView.Native', None)
        if not hwnd:
            return None
        u.GetWindowThreadProcessId(w.HWND(hwnd), c.byref(child_pid))
        if child_pid.value == pid:
            return hwnd


class Window:
    desktop = None

    def __init__(self, exe, *paths, renderer='auto'):
        self.args = [str(Path(p).resolve()) for p in (exe, *paths)]
        self.env = dict(os.environ, BLINKVIEW_OFFSCREEN='1', BLINKVIEW_TRACE='1',
                        BLINKVIEW_RENDERER=renderer,
                        LOCALAPPDATA=str(Path(tempfile.gettempdir()) / f'BlinkView-bench-{os.getpid()}'))
        self.events = []
        self.stream = queue.Queue()
        self.hwnd = None

    def __enter__(self):
        self.start = qpc()
        if self.desktop:
            from desktop import Process
            self.proc = Process(self.desktop, self.args, self.env)
        else:
            self.proc = subprocess.Popen(self.args, env=self.env, stdout=subprocess.PIPE,
                                         stderr=subprocess.PIPE, stdin=subprocess.DEVNULL)
        threading.Thread(target=self._read, daemon=True).start()
        try:
            self.wait('window')
            self.hwnd = locate(self.proc.pid)
            if not self.hwnd:
                raise RuntimeError('Missing native window')
            return self
        except BaseException:
            self.__exit__(None, None, None)
            raise

    def _read(self):
        for line in self.proc.stdout:
            self.stream.put(line.decode('ascii').strip())
        self.stream.put(None)

    def wait(self, *stages, index=None, timeout=8):
        deadline = time.monotonic() + timeout
        while True:
            try:
                line = self.stream.get(timeout=max(0, deadline - time.monotonic()))
            except queue.Empty:
                last = [(a.stage, a.index) for a in self.events[-8:]]
                raise TimeoutError((stages, index, last)) from None
            if line is None:
                raise RuntimeError((self.proc.wait(), self.proc.stderr.read()[:400]))
            name, *values = line.split(',')
            e = Event(name, *map(int, values))
            self.events.append(e)
            if (not stages or name in stages) and (index is None or e.index == index):
                return e

    def post(self, msg, wp=0, lp=0):
        if not u.PostMessageW(self.hwnd, msg, wp, lp):
            raise c.WinError(c.get_last_error())

    def key(self, vk, n=1):
        for _ in range(n):
            self.post(0x100, ord(vk) if isinstance(vk, str) else vk)
            self.post(0x101, ord(vk) if isinstance(vk, str) else vk, 0xc0000001)

    def sync(self, message=0, wp=0, lp=0):
        if not u.SendMessageTimeoutW(self.hwnd, message, wp, lp, 2, 3000, None):
            raise TimeoutError('Viewer not responding')

    @property
    def title(self):
        text = c.create_unicode_buffer(1024)
        u.GetWindowTextW(w.HWND(self.hwnd), text, len(text))
        return text.value

    @property
    def size(self):
        rect = w.RECT()
        if not u.GetClientRect(w.HWND(self.hwnd), c.byref(rect)):
            raise c.WinError(c.get_last_error())
        return rect.right, rect.bottom

    def close(self):
        if self.proc.poll() is None and self.hwnd:
            self.post(0x10)
            if self.proc.wait(timeout=3) != 0:
                raise RuntimeError(self.proc.returncode)

    def __exit__(self, ty, *_):
        try:
            self.close()
            if not ty and self.proc.returncode:
                raise RuntimeError(self.proc.returncode)
        finally:
            if self.proc.poll() is None:
                self.proc.kill()
                self.proc.wait()
            self.proc.stdout.close()
            self.proc.stderr.close()


def run_benchmark(action):
    import sys
    if '--desktop' not in sys.argv:
        return action()
    from desktop import isolated
    sys.argv.remove('--desktop')
    with isolated() as name:
        Window.desktop = name
        try:
            return action()
        finally:
            Window.desktop = None


if __name__ == '__main__':
    import sys
    with Window(*sys.argv[1:]) as viewer:
        viewer.wait('idle')
        print(viewer.title, viewer.size)
        for row in viewer.events:
            print(row.stage, row.index, round(row.since(viewer.start), 2),
                  round(row.entry_us/1000, 2), round(row.private/2**20, 2),
                  round(row.peak_private/2**20, 2), row.gpu)
