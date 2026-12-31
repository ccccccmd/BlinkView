"""Reject a cross-built or emulated viewer before running the ARM64 window tests."""
import ctypes as c
from ctypes import wintypes as w
from pathlib import Path
import struct
import sys

from window import Window

ARM64 = 0xAA64
UNKNOWN = 0  # IsWow64Process2 returns UNKNOWN for a native process.


def verify(exe):
    data = exe.read_bytes()
    offset, = struct.unpack_from('<I', data, 0x3c)
    signature, machine = struct.unpack_from('<4sH', data, offset)
    if (signature, machine) != (b'PE\0\0', ARM64):
        raise ValueError(f'Expected ARM64 PE, got {signature!r} machine={machine:#x}')
    if b'processorArchitecture="arm64"' not in data:
        raise ValueError('Missing ARM64 application manifest')

    api = c.WinDLL('kernel32', use_last_error=True)
    api.OpenProcess.argtypes = [w.DWORD, w.BOOL, w.DWORD]
    api.OpenProcess.restype = w.HANDLE
    api.IsWow64Process2.argtypes = [w.HANDLE, c.POINTER(w.WORD), c.POINTER(w.WORD)]
    api.CloseHandle.argtypes = [w.HANDLE]
    with Window(exe, 'tests/samples/road.webp') as view:
        view.wait('image')
        process = api.OpenProcess(0x1000, False, view.proc.pid)  # QUERY_LIMITED_INFORMATION
        if not process:
            raise c.WinError(c.get_last_error())
        try:
            guest, native = w.WORD(), w.WORD()
            if not api.IsWow64Process2(process, c.byref(guest), c.byref(native)):
                raise c.WinError(c.get_last_error())
            if (guest.value, native.value) != (UNKNOWN, ARM64):
                raise ValueError(f'Emulated or wrong host: {guest.value:#x}, {native.value:#x}')
        finally:
            api.CloseHandle(process)
    print(f'Native Windows ARM64, PE machine {machine:#x}, {len(data)} bytes, WebP opened')


if __name__ == '__main__':
    verify(Path(sys.argv[1]))
