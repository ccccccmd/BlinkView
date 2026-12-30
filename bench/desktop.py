"""Optional Win32 test desktop for normally positioned windows without changing focus.

The caller owns the desktop and each child. Never switches the user's input desktop.
"""
import contextlib
import ctypes as c
from ctypes import wintypes as w
import io
import msvcrt
import os
import subprocess
import uuid

u = c.WinDLL('user32', use_last_error=True)
k = c.WinDLL('kernel32', use_last_error=True)
u.CreateDesktopW.restype = w.HANDLE
u.GetThreadDesktop.restype = w.HANDLE


class StartupInfo(c.Structure):
    _fields_ = [('size', w.DWORD), ('reserved', w.LPWSTR), ('desktop', w.LPWSTR),
                ('title', w.LPWSTR), ('geometry', w.DWORD*7), ('flags', w.DWORD),
                ('show', w.WORD), ('reserved_size', w.WORD), ('reserved_ptr', c.c_void_p),
                ('stdin', w.HANDLE), ('stdout', w.HANDLE), ('stderr', w.HANDLE)]


class ProcessInfo(c.Structure):
    _fields_ = [('process', w.HANDLE), ('thread', w.HANDLE), ('pid', w.DWORD), ('tid', w.DWORD)]


@contextlib.contextmanager
def isolated():
    old = w.HANDLE(u.GetThreadDesktop(k.GetCurrentThreadId()))
    name = 'BlinkViewTest-' + uuid.uuid4().hex
    # CREATEWINDOW, READOBJECTS, WRITEOBJECTS, ENUMERATE. No switch rights.
    desktop = w.HANDLE(u.CreateDesktopW(name, None, None, 0, 0xc3, None))
    if not desktop.value:
        raise c.WinError(c.get_last_error())
    try:
        if not u.SetThreadDesktop(desktop):
            raise c.WinError(c.get_last_error())
        yield name
    finally:
        u.SetThreadDesktop(old)
        u.CloseDesktop(desktop)


class Process:
    """Launch on the specified desktop and capture the viewer's event stream."""
    def __init__(self, name, args, env):
        env = env.copy()
        env.pop('BLINKVIEW_OFFSCREEN', None)
        block = '\0'.join(f'{a}={b}' for a, b in sorted(env.items(), key=lambda kv: kv[0].upper()))
        env_text = c.create_unicode_buffer(block + '\0')
        command = c.create_unicode_buffer(subprocess.list2cmdline(args))
        read, write = os.pipe()
        self.stdout = os.fdopen(read, 'rb')
        self.stderr = io.BytesIO()
        self.returncode = None
        info = ProcessInfo()
        startup = StartupInfo()
        startup.size = c.sizeof(startup)
        startup.desktop = name
        startup.flags = 0x100  # STARTF_USESTDHANDLES
        try:
            with open(os.devnull, 'r+b', buffering=0) as null:
                os.set_inheritable(write, True)
                os.set_inheritable(null.fileno(), True)
                startup.stdout = msvcrt.get_osfhandle(write)
                startup.stdin = startup.stderr = msvcrt.get_osfhandle(null.fileno())
                if not k.CreateProcessW(args[0], command, None, None, True, 0x400,
                                        env_text, None, c.byref(startup), c.byref(info)):
                    raise c.WinError(c.get_last_error())
        except BaseException:
            self.stdout.close()
            raise
        finally:
            os.close(write)
        self._handle = info.process
        self.pid = info.pid
        k.CloseHandle(w.HANDLE(info.thread))

    def poll(self):
        if self.returncode is None and k.WaitForSingleObject(w.HANDLE(self._handle), 0) == 0:
            status = w.DWORD()
            k.GetExitCodeProcess(w.HANDLE(self._handle), c.byref(status))
            self.returncode = status.value
            k.CloseHandle(w.HANDLE(self._handle))
        return self.returncode

    def wait(self, timeout=10):
        if self.poll() is None:
            if k.WaitForSingleObject(w.HANDLE(self._handle), int(timeout*1000)) != 0:
                raise TimeoutError('Viewer exit')
        return self.poll()

    def kill(self):
        if self.poll() is None:
            k.TerminateProcess(w.HANDLE(self._handle), 1)
