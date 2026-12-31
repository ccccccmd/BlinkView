"""Compare live allocations at matching idle and eviction boundaries on Windows x64."""
import argparse
import csv
import ctypes as c
from ctypes import wintypes as w
import hashlib
import os
from pathlib import Path
import shutil
from statistics import median
import tempfile
import time

from motion import wheel_point
from smoke import sample
from surface import Surface
from window import Window, qpc, run_benchmark, u

MIB = 1 << 20
PROBE = 0x805B
CLOSED = 99999
FIELDS = ('id rust_bytes rust_blocks heaps private_bytes peak_bytes live_bytes free_bytes '
          'committed_bytes live_blocks large_bytes small_blocks small_bytes exact256 summary_gap').split()
PHASES = ('idle', 'trim', 'resume')


def album(directory, fixtures, mixed):
    """Generate the same 23 positions on both builds. Two are deliberately broken."""
    sources = {
        2: 'road.webp', 3: 'screen-4k.png', 4: 'lake-24MP-seq.jpg', 6: 'scroll.png',
        8: 'coast-progressive.jpg', 10: 'coast-24MP.jpg', 12: 'road.webp',
        14: 'lake-24MP.jpg', 17: 'lake-24MP-seq.jpg', 19: 'screen-4k.png',
        21: 'road.webp', 22: 'icon.png',
    } if mixed else {}
    damaged = {9: ('.jpg', b'\xff\xd8\xff\xe0'), 16: ('.png', b'\x89PNG\r\n\x1a\n')}
    files = {}
    for i in range(1, 24):
        if i in sources:
            src = fixtures / sources[i]
            dest = directory / f'{i:02}{src.suffix}'
            shutil.copyfile(src, dest)
        else:
            extension, payload = damaged.get(i, ('.png', sample(i + 37)))
            dest = directory / f'{i:02}{extension}'
            dest.write_bytes(payload)
        files[i] = dest
    return files


def digest(files):
    h = hashlib.sha256()
    for path in files.values():
        h.update(hashlib.sha256(path.read_bytes()).digest())
    return h.hexdigest()


def event(viewer, start, stage, index=None):
    deadline = time.monotonic() + 20
    while True:
        e = viewer.wait(stage, 'error', index=index, timeout=max(0, deadline - time.monotonic()))
        if e.tick >= start:
            if e.stage != stage or e.gpu or e.cache > 20 * MIB:
                raise RuntimeError(f'Unexpected event at {index}: {e}')
            return e


class Session:
    def __init__(self, viewer, files):
        self.v = viewer
        self.files = files
        self.point = wheel_point(viewer)
        self.flips = self.errors = self.completed = self.cancelled = 0

    def go(self, i, key, n=1):
        start = qpc()
        self.v.key(key, n)
        stage = 'error' if i in (9, 16) else 'image'
        e = event(self.v, start, stage, i)
        if not self.v.title.startswith(self.files[i].name):
            raise RuntimeError(f'Unexpected destination, wanted index {i}')
        self.errors += int(stage == 'error')
        return e

    def wheel(self, delta):
        self.v.post(0x20A, ((delta * 120) & 65535) << 16, self.point)

    def exercise(self, cycle):
        for i in range(2, 24):
            self.go(i, 39)
        for i in range(22, 0, -1):
            self.go(i, 37)
        self.flips += 44

        for _ in range(2):
            self.go(23, 39, 22)
            self.go(1, 37, 22)
        self.v.key(39, 14)
        self.v.key(37, 14)
        time.sleep(.19)
        deadline = time.monotonic() + 4
        while not self.v.title.startswith(self.files[1].name):
            self.v.sync()
            if time.monotonic() >= deadline:
                raise RuntimeError('Navigation did not return to the first image')
            time.sleep(.025)

        for i in (4, 8, 10, 14, 17):
            self.go(i, 39, i - 1)
            for _ in range(5):
                self.wheel(1)
            time.sleep(.006)
            for _ in range(3):
                self.wheel(-1)
            self.go(1, 36)
            self.cancelled += 1

        self.go(4, 39, 3)
        start = qpc()
        self.wheel(1)
        event(self.v, start, 'detail', 4)
        self.completed += 1
        self.v.key('0')
        time.sleep(.045)
        self.go(1, 36)
        if cycle % 2 == 0:
            self.v.key('G')
            time.sleep(.32)
            self.go(23, 35)
            time.sleep(.25)
            self.go(1, 36)
            self.v.key('G')
            time.sleep(.18)

    def measure(self, seq, phase, cache, cycle):
        token = 10 * seq + PHASES.index(phase)
        reply = c.c_size_t()
        ok = u.SendMessageTimeoutW(self.v.hwnd, PROBE, token, 0, 2, 5000, c.byref(reply))
        if not ok or reply.value != 1:
            raise RuntimeError(f'Heap probe unavailable at {seq}/{phase}')
        h = w.HANDLE(self.v.proc._handle)
        handles = w.DWORD()
        if not c.windll.kernel32.GetProcessHandleCount(h, c.byref(handles)):
            raise RuntimeError('Could not count process handles')
        return dict(id=token, group=seq, phase=phase, cycle=cycle, cache=cache,
                    flips=self.flips, errors=self.errors, zoom=self.completed, interrupts=self.cancelled,
                    handles=handles.value, gdi=u.GetGuiResources(h, 0), user=u.GetGuiResources(h, 1))

    def collect(self, groups, mixed):
        rows = []
        cycle = 0
        with Surface(self.v.size) as surface:
            for seq in range(1, groups + 1):
                if mixed:
                    for _ in range(3 if seq == groups else 4):
                        cycle += 1
                        self.exercise(cycle)
                self.go(2, 39)
                self.go(3, 39)
                start = qpc()
                self.go(1, 36)
                idle = event(self.v, start, 'idle', 1)
                if not idle.cache:
                    raise RuntimeError('Expected a populated neighbor cache')
                rows.append(self.measure(seq, 'idle', idle.cache, cycle))

                trim = event(self.v, start, 'trim', 1)
                if trim.cache:
                    raise RuntimeError('Cache did not clear')
                time.sleep(.22)
                surface.paint(self.v)
                if surface.rgb(surface.width // 2, surface.height // 2) != bytes((38, 110, 183)):
                    raise RuntimeError('Original marker did not survive idle eviction')
                rows.append(self.measure(seq, 'trim', trim.cache, cycle))

                self.go(2, 39)
                resumed = self.go(1, 37)
                time.sleep(.30)
                rows.append(self.measure(seq, 'resume', resumed.cache, cycle))
                print(f'Group {seq}/{groups}, cycles={cycle}, flips={self.flips}, '
                      f'trim private={trim.private/MIB:.3f} MiB', flush=True)
        if self.errors != cycle * 4 or self.flips != cycle * 44 or self.cancelled != cycle * 5:
            raise RuntimeError('Incomplete navigation workload')
        return rows


def combine(raw, rows):
    with raw.open(encoding='ascii', newline='') as f:
        data = [dict(zip(FIELDS, map(int, r), strict=True)) for r in csv.reader(f)]
    expected = [x['id'] for x in rows] + [CLOSED]
    if [r['id'] for r in data] != expected:
        raise RuntimeError('Missing, duplicate or reordered heap snapshots')
    for row, snap in zip(rows, data[:-1], strict=True):
        if not snap['heaps'] or snap['live_bytes'] < snap['rust_bytes'] or not row['gdi']:
            raise RuntimeError('Invalid or incomplete process measurements')
        row.update(snap)
    return data[-1]


def summarize(name, rows, closed):
    trims = [r for r in rows if r['phase'] == 'trim']
    n = min(5, len(trims) // 2)
    text = [f'### {name} · {len(trims)} evictions',
            f'Medians of the first and last {n} evictions. Memory columns use bytes.',
            '', '| Metric | First | Last | Change | Min | Max |',
            '|:--|--:|--:|--:|--:|--:|']
    for key in FIELDS[1:] + ['handles', 'gdi', 'user']:
        values = [t[key] for t in trims]
        a, b = median(values[:n]), median(values[-n:])
        text.append(f'| {key} | {a:,} | {b:,} | {b-a:+,} | {min(values):,} | {max(values):,} |')
    small = [t['small_bytes'] for t in trims]
    increments = sum(b-a == 256 for a, b in zip(small, small[1:]))
    text += ['', f'Exactly +256 bytes in the 256–511 B bucket: {increments}/{len(trims)-1} intervals.',
             f'After window teardown: {closed["rust_bytes"]} Rust bytes, '
             f'{closed["rust_blocks"]} Rust blocks, {closed["small_bytes"]} small-block bytes.',
             'A completed run validates the workload. Inspect trends before classifying a leak.', '']
    return '\n'.join(text)


def run(args, name, groups):
    with tempfile.TemporaryDirectory(prefix='BlinkView-Heap-') as tmp:
        folder = Path(tmp) / 'album'
        folder.mkdir()
        files = album(folder, args.samples, name == 'mixed')
        original = digest(files)
        raw = Path(tmp) / 'heap.csv'
        viewer = Window(args.exe, files[1], renderer='gdi')
        viewer.env['BLINKVIEW_HEAP_CSV'] = str(raw)
        with viewer as v:
            event(v, v.start, 'image', 1)
            if not any(e.stage == 'directory' for e in v.events):
                v.wait('directory', timeout=20)
            width, height = v.size
            print(f'{name}: {width}x{height}, corpus={original}', flush=True)
            rows = Session(v, files).collect(groups, name == 'mixed')
            if any(e.cache > 20*MIB or e.gpu for e in v.events):
                raise RuntimeError('Rendering mode or cache invariant changed')
        if digest(files) != original:
            raise RuntimeError('Album content changed')
        closed = combine(raw, rows)
        with (args.out / f'{name}.csv').open('w', newline='', encoding='utf8') as f:
            writer = csv.DictWriter(f, fieldnames=rows[0].keys())
            writer.writeheader()
            writer.writerows(rows)
        return dict(corpus=original, width=width, height=height,
                    closed=closed, groups=groups), summarize(name, rows, closed)


def main():
    import json
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('exe', type=Path)
    parser.add_argument('--samples', type=Path, default=Path('tests/samples'))
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--groups', type=int, default=22)
    parser.add_argument('--control', type=int, default=12)
    args = parser.parse_args()
    if min(args.groups, args.control) < 2 or max(args.groups, args.control) > 100:
        parser.error('Expected between 2 and 100 groups')
    if not Window.desktop:
        parser.error('Use --desktop for isolated measurements')
    args.out.mkdir(parents=True, exist_ok=True)
    meta = dict(sha256=hashlib.sha256(args.exe.read_bytes()).hexdigest())
    for name, groups in [('control', args.control), ('mixed', args.groups)]:
        meta[name], summary = run(args, name, groups)
        print(summary, flush=True)
        if 'GITHUB_STEP_SUMMARY' in os.environ:
            with open(os.environ['GITHUB_STEP_SUMMARY'], 'a', encoding='utf8') as f:
                print(summary, file=f)
        (args.out / 'metadata.json').write_text(json.dumps(meta, indent=2) + '\n', encoding='utf8')


if __name__ == '__main__':
    run_benchmark(main)
