"""Exercise setup in an isolated folder and disposable HKCU namespace.

The test compiler flag replaces the real registry roots and shortcut destinations.
Neither the production installer nor the test build requests elevation in this test.
"""

import argparse
import ctypes
from ctypes import wintypes as win
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
import uuid
import winreg
import zipfile

from installer import VERSION, compile_setup, digest

ROOT = winreg.HKEY_CURRENT_USER
FLAGS = winreg.KEY_READ | winreg.KEY_WOW64_64KEY
ARP = r"Microsoft\Windows\CurrentVersion\Uninstall\BlinkView"
TYPES = ".jpg .jpeg .jpe .jfif .png .webp .bmp .dib .gif .tif .tiff .ico .heic .heif .avif .jxr".split()


def read(key, name=""):
    try:
        with winreg.OpenKey(ROOT, key, 0, FLAGS) as handle:
            return winreg.QueryValueEx(handle, name)[0]
    except FileNotFoundError:
        return None


def remove_test_key(identifier):
    # No application-supplied path is passed to the cleanup function.
    if uuid.UUID(identifier).hex != identifier:
        raise ValueError("Invalid test key")

    def remove(key):
        with winreg.OpenKey(ROOT, key, 0, FLAGS) as handle:
            count = winreg.QueryInfoKey(handle)[0]
            names = [winreg.EnumKey(handle, index) for index in range(count)]
        for name in names:
            remove(key + "\\" + name)
        winreg.DeleteKeyEx(ROOT, key, winreg.KEY_WOW64_64KEY)

    try:
        remove(r"Software\BlinkView-Test-" + identifier)
    except FileNotFoundError:
        pass


def call(exe, *args, folder=None, in_place=False, expect=0):
    command = subprocess.list2cmdline([str(exe), "/S", *args])
    # NSIS directory overrides must be the final argument, without quotes.
    if in_place:
        command += " _?=" + str(exe.parent)
    elif folder is not None:
        command += " /D=" + str(folder)
    result = subprocess.run(command, timeout=40, cwd=exe.parent.parent)
    assert result.returncode == expect, (exe.name, args, result.returncode, expect)


def locked_repair(setup, viewer, args):
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.CreateFileW.argtypes = [win.LPCWSTR, win.DWORD, win.DWORD, win.LPVOID,
                                   win.DWORD, win.DWORD, win.HANDLE]
    kernel.CreateFileW.restype = win.HANDLE
    kernel.CloseHandle.argtypes = [win.HANDLE]
    handle = kernel.CreateFileW(str(viewer), 0x80000000, 1, None, 3, 0, None)
    if handle == win.HANDLE(-1).value:
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        call(setup, *args, expect=2)
    finally:
        kernel.CloseHandle(handle)


def short_name(folder):
    # Volumes with 8.3 generation disabled can return the original spelling.
    convert = ctypes.WinDLL("kernel32").GetShortPathNameW
    convert.argtypes = [win.LPCWSTR, win.LPWSTR, win.DWORD]
    convert.restype = win.DWORD
    buffer = ctypes.create_unicode_buffer(1024)
    size = convert(str(folder), buffer, len(buffer))
    if not size:
        return folder
    assert size < len(buffer)
    alias = Path(buffer.value)
    assert alias.samefile(folder)
    return alias


def verify(setup, package, root, all_users, custom):
    scope = "all" if all_users else "current"
    options = ["/ALLUSERS", "/LANG=en"] if all_users else ["/LANG=zh-CN"]
    reg = root + "\\" + scope + "\\"
    uninstall = reg + ARP
    destination = setup.parent / ("公共安装 目录" if all_users else "安装测试 目录") / "BlinkView"
    if custom:
        destination = setup.parent / ("All Users" if all_users else "自选位置") / "我的工具"
    path = destination if custom else None
    viewer = destination / "BlinkView.exe"
    uninstaller = destination / "Uninstall.exe"
    menu = destination.parent / "Menu" / "BlinkView.lnk"
    desktop = destination.parent / "Desktop" / "BlinkView.lnk"
    outsider = destination / "photo.txt"
    # First run must create both parent and leaf, including after elevation.
    # The installer used to reject missing paths even though empty ones worked.
    assert not destination.parent.exists()
    call(setup, *options, "/DESKTOP", folder=path)
    assert viewer.is_file() and uninstaller.is_file()
    assert read(uninstall, "InstallLocation") == str(destination)
    alias = short_name(destination)
    if custom:
        call(setup, *options, "/DESKTOP", folder=alias)
        assert read(uninstall, "InstallLocation") == str(destination)
    uninstall_and_wait(alias / "Uninstall.exe", uninstall, destination, menu, desktop)
    assert not destination.exists() and not menu.exists() and not desktop.exists()

    # Repeat with an existing parent, a regular file, then a nonempty folder.
    destination.write_bytes(b"personal file")
    call(setup, *options, folder=path, expect=2)
    assert destination.read_bytes() == b"personal file"
    destination.unlink()
    destination.mkdir()
    outsider.write_bytes(b"personal file")
    call(setup, *options, folder=path, expect=2)
    assert not viewer.exists() and read(uninstall, "InstallLocation") is None
    assert outsider.read_bytes() == b"personal file"
    outsider.unlink()
    call(setup, *options, "/DESKTOP", folder=path)
    with zipfile.ZipFile(package) as archive:
        for name in archive.namelist():
            assert (destination / name).read_bytes() == archive.read(name), name
    assert menu.is_file() and desktop.is_file() and uninstaller.is_file()
    assert read(uninstall, "InstallLocation") == str(destination)
    assert read(uninstall, "DisplayVersion") == VERSION
    assert read(uninstall, "QuietUninstallString") == f'"{uninstaller}" /S'
    command = reg + r"Classes\BlinkView.Image\shell\open\command"
    assert read(command) == f'"{viewer}" "%1"'
    assert read(reg + "RegisteredApplications", "BlinkView") == reg + r"BlinkView\Capabilities"
    app = reg + r"Classes\Applications\BlinkView.exe"
    associations = reg + "Classes\\SystemFileAssociations\\"
    label = "Open with BlinkView" if all_users else "用 BlinkView 打开"
    assert read(app, "FriendlyAppName") == "BlinkView"
    assert read(app + r"\shell\open\command") == f'"{viewer}" "%1"'
    for ext in TYPES:
        assert read(reg + "Classes\\" + ext) is None
        assert read(reg + "Classes\\" + ext + r"\OpenWithProgids", "BlinkView.Image") == ""
        assert read(reg + r"BlinkView\Capabilities\FileAssociations", ext) == "BlinkView.Image"
        assert read(app + r"\SupportedTypes", ext) == ""
        verb = associations + ext + r"\shell\BlinkView.Open"
        assert read(verb) == label and read(verb, "Icon") == f'"{viewer}",0'
        assert read(verb, "MultiSelectModel") == "Single"
        assert read(verb + r"\command") == f'"{viewer}" "%1"'
    assert read(reg + r"Classes\*\shell\BlinkView.Open\command") is None
    assert read(associations + r".txt\shell\BlinkView.Open\command") is None

    locked_repair(setup, viewer, options)
    call(setup, *options, folder=destination.parent / "another", expect=2)
    if custom:
        other = destination.parent / "another"
        other.mkdir()
        misplaced = other / uninstaller.name
        shutil.copyfile(uninstaller, misplaced)
        # _?= runs this test copy in place and returns the uninstaller status.
        call(misplaced, in_place=True, expect=2)
        assert viewer.exists() and read(uninstall, "InstallLocation") == str(destination)
    outsider.write_bytes(b"preserve this file")
    call(setup, *options, "/NODESKTOP")
    assert not desktop.exists() and menu.is_file()
    uninstall_and_wait(uninstaller, uninstall, viewer, menu, desktop)
    assert not viewer.exists() and not menu.exists()
    assert outsider.read_bytes() == b"preserve this file"
    assert read(command) is None and read(reg + "RegisteredApplications", "BlinkView") is None
    assert read(reg + r"Classes\.png\OpenWithProgids", "BlinkView.Image") is None
    assert read(app + r"\shell\open\command") is None
    for ext in TYPES:
        assert read(app + r"\SupportedTypes", ext) is None
        assert read(associations + ext + r"\shell\BlinkView.Open\command") is None
    assert list(destination.iterdir()) == [outsider]
    print(f"Passed {scope} {'custom' if custom else 'default'} fresh install, repair, removal")


def uninstall_and_wait(uninstaller, uninstall, *removed):
    # NSIS runs a temporary copy. Its launcher can exit before the child removes
    # the install folder, even after Uninstall.exe and the ARP entry are gone.
    call(uninstaller)
    end = time.monotonic() + 40
    while True:
        pending = [path.name for path in (uninstaller, *removed) if path.exists()]
        if read(uninstall, "DisplayName") is not None:
            pending.append("uninstall registration")
        if not pending:
            return
        if time.monotonic() > end:
            raise TimeoutError(f"Uninstall left {', '.join(pending)} in {uninstall}")
        time.sleep(.05)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--package", required=True, type=Path)
    parser.add_argument("--makensis", default="makensis.exe")
    args = parser.parse_args()
    if not __debug__:
        raise RuntimeError("Run tests without Python optimization")
    test_id = uuid.uuid4().hex
    key = "Software\\BlinkView-Test-" + test_id
    with tempfile.TemporaryDirectory(prefix="BlinkView-") as temp:
        try:
            setup = compile_setup(args.package, digest(args.package), args.makensis,
                                  Path(temp), test_id=test_id)
            for machine in (False, True):
                for custom in (False, True):
                    verify(setup, args.package, key, machine, custom)
        finally:
            remove_test_key(test_id)


if __name__ == "__main__":
    main()
