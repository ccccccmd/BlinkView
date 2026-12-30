"""Stress navigation, decoded-byte limits and idle eviction on files generated here."""
import argparse
import csv
import ctypes as c
from ctypes import wintypes as w
import os
from pathlib import Path
import tempfile
import time

from smoke import sample
from window import Window, qpc, u
from surface import Surface

MIB = 1 << 20


def resources(v):
    gdi = u.GetGuiResources(w.HANDLE(int(v.proc._handle)), 0)
    user = u.GetGuiResources(w.HANDLE(int(v.proc._handle)), 1)
    return gdi, user


def make_album(folder, count):
    shape = sample(100)
    for i in range(1, 101):
        (folder/f'图 {i}.png').write_bytes(sample(i))
    first = folder/'图 1.png'
    for i in range(101, count+1):
        name = folder/f'图 {i}.png'
        try:
            os.link(first, name)
        except OSError:
            name.write_bytes(shape)
    print(f'generated {count} files in an isolated folder', flush=True)


def stress(exe, folder, count, steps):
    with Window(exe, folder/'图 1.png') as v:
        image = v.wait('image')
        scan = v.wait('directory', timeout=20)
        assert scan.tick >= image.tick and scan.index == 1
        print(f'first {image.since(v.start):.2f} ms, directory +{scan.since(image.tick):.2f} ms')
        v.key(35)
        v.wait('image', index=count)
        assert v.title.startswith(f'图 {count}.png ')
        v.key(36)
        v.wait('image', index=1)
        v.key('G')
        time.sleep(.4)
        with Surface(v.size) as dib:
            dib.paint(v)
            before = resources(v)
            start = qpc()
            for i in range(steps):
                index = 2+i
                v.key(39)
                event = v.wait('image', index=index)
                assert event.cache <= 20*MIB, event
                if i % 37 == 0:
                    dib.paint(v)
                    if index <= 100:
                        assert dib.rgb(dib.width//2, dib.height//2)[0] == index
            elapsed = event.since(start)
            print(f'{steps} sequential flips {elapsed:.2f} ms')
            v.key('G')
            v.key(36)
            v.wait('image', index=1)
            for _ in range(10):
                v.key(39, 50)
                v.key(37, 3)
                v.wait('image', index=48)
                v.key(36)
                v.wait('image', index=1)
            time.sleep(.6)
            assert v.title.startswith('图 1.png ')
            dib.paint(v)
            assert dib.rgb(dib.width//2, dib.height//2)[0] == 1
            after = resources(v)
            print('GDI/USER objects', before, after)
            assert after[0] <= before[0]+8 and after[1] <= before[1]+8
        peak = max(e.cache for e in v.events)
        assert peak <= 20*MIB
        current = v.wait('idle',timeout=6)
        trim = v.wait('trim',timeout=16)
        assert trim.cache == 0
        print('cache high water %.2f MiB, private idle %.2f, trimmed %.2f, peak %.2f' %
              (peak/MIB, current.private/MIB, trim.private/MIB, trim.peak_private/MIB))
        v.key(39)
        v.wait('image', index=2)
        assert v.title.startswith('图 2.png ')
        v.sync()
        return dict(first_ms=image.since(v.start), scan_ms=scan.since(image.tick),
                    flips_ms=elapsed, cache_mib=peak/MIB, idle_mib=current.private/MIB,
                    trim_mib=trim.private/MIB, peak_mib=trim.peak_private/MIB,
                    width=v.size[0], height=v.size[1], files=count, steps=steps,
                    desktop="isolated" if Window.desktop else "offscreen",
                    gdi_delta=after[0]-before[0], user_delta=after[1]-before[1])


def compare(cases, runs, count, steps, out=None, *, desktop=False):
    if not desktop:
        return _compare(cases, runs, count, steps, out)
    from desktop import isolated
    previous = Window.desktop
    with isolated() as name:
        Window.desktop = name
        try:
            return _compare(cases, runs, count, steps, out)
        finally:
            Window.desktop = previous


def _compare(cases, runs, count, steps, out):
    rows = []
    with tempfile.TemporaryDirectory(prefix='BlinkView-Stress-') as d:
        make_album(Path(d), count)
        for n in range(runs):
            for label, exe in cases:
                print(f'{label} run {n+1}', flush=True)
                row = stress(exe, Path(d), count, steps)
                rows.append(dict(label=label, run=n+1, **row))
            cases = cases[1:] + cases[:1]
    if out:
        out.parent.mkdir(exist_ok=True, parents=True)
        with out.open('w', encoding='utf8', newline='') as f:
            writer = csv.DictWriter(f, fieldnames=list(rows[0]))
            writer.writeheader()
            writer.writerows(rows)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('exe')
    parser.add_argument('--desktop', action='store_true', help='normal window on an isolated desktop')
    parser.add_argument('--baseline', help='optional comparison executable with the same cache limit')
    parser.add_argument('--runs', type=int, default=1)
    parser.add_argument('--count', type=int, default=10000)
    parser.add_argument('--steps', type=int, default=500)
    parser.add_argument('--out', type=Path)
    args = parser.parse_args()
    assert args.count > max(100, args.steps) and args.runs > 0 and args.steps > 0
    cases = [('candidate', args.exe)]
    if args.baseline:
        cases.insert(0, ('baseline', args.baseline))
    compare(cases, args.runs, args.count, args.steps, args.out, desktop=args.desktop)
