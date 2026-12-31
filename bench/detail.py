"""Wait for the JPEG detail paint even when a decode outlasts the sampling window."""
import csv
import hashlib
from pathlib import Path
import random
import subprocess
from tempfile import TemporaryDirectory
import time

from desktop import isolated
from motion import wheel_point
from window import Window, qpc


def noise_images(folder, encoder):
    # High entropy prevents the viewer from retaining the first zoom level.
    source = folder / 'source.ppm'
    rng = random.Random(42)
    with source.open('wb') as f:
        f.write(b'P6\n6000 4000\n255\n')
        for _ in range(4000):
            f.write(rng.randbytes(6000 * 3))
    images = [folder / 'dense-standard.jpg', folder / 'dense-progressive.jpg']
    for dest, options in zip(images, [[], ['-progressive']]):
        subprocess.run([encoder, '-quality', '88', *options, '-outfile', dest, source],
                       check=True)
    return images


def trial(exe, image):
    with Window(exe, image) as v:
        opened = v.wait('image', timeout=20)
        for stage in ('controls', 'directory'):
            if not any(e.stage == stage for e in v.events):
                v.wait(stage)
        point = wheel_point(v)
        time.sleep(0.16)
        start = qpc()
        v.post(0x20a, 120 << 16, point)
        end = v.wait('detail', timeout=20)
        width, height = v.size
        if opened.gpu != end.gpu or end.tick <= start:
            raise ValueError('inconsistent JPEG paint events')
        return dict(width=width, height=height, desktop='isolated', gpu=end.gpu,
                    full_ms=opened.since(v.start), openpeak_mib=opened.peak_private / (1 << 20),
                    detail_ms=end.since(start), peak_mib=end.peak_private / (1 << 20),
                    private_mib=end.private / (1 << 20), working_mib=end.working / (1 << 20))


def measure_details(builds, samples, out, runs):
    encoder = Path(__file__).resolve().parents[1] / '.local/jpeg-3.2.2/bin/cjpeg.exe'
    with TemporaryDirectory() as tmp:
        images = [samples / 'coast-many.jpg', *noise_images(Path(tmp), encoder)]
        hashes = {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in images}
        with isolated() as desktop, out.open('x', encoding='utf8', newline='') as f:
            previous = Window.desktop
            Window.desktop = desktop
            try:
                writer = None
                for n in range(runs + 1):
                    for i, image in enumerate(images):
                        order = builds if (n + i) % 2 else reversed(builds)
                        for label, exe in order:
                            row = trial(exe, image)
                            if n == 0:
                                continue
                            row.update(label=label, sample=image.name, run=n,
                                       sha256=hashes[image.name])
                            if writer is None:
                                writer = csv.DictWriter(f, fieldnames=list(row))
                                writer.writeheader()
                            writer.writerow(row)
            finally:
                Window.desktop = previous
    return hashes
