"""Generate deterministic local inputs for codec, window and stress checks."""
import argparse
from pathlib import Path
import struct
import subprocess
from tempfile import TemporaryDirectory
import zlib

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / 'tests' / 'samples'


def chunk(kind, data):
    checksum = zlib.crc32(kind + data)
    return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', checksum)


def png(name, width, height):
    header = struct.pack('>IIBBBBB', width, height, 8, 2, 0, 0, 0)
    compressor = zlib.compressobj(4)
    compressed = bytearray()
    for y in range(height):
        rgb = (y % 236, 132, 79) if y % 32 > 10 else (47, 50, 53)
        compressed.extend(compressor.compress(b'\0' + bytes(rgb) * width))
    compressed.extend(compressor.flush())
    payload = chunk(b'IHDR', header) + chunk(b'IDAT', compressed) + chunk(b'IEND', b'')
    (TARGET / name).write_bytes(b'\x89PNG\r\n\x1a\n' + payload)


def jpeg_pair(encoder, variants):
    # Encode identical input both ways. Tests compare the final pixels exactly.
    with TemporaryDirectory(dir=ROOT / '.local') as tmp:
        source = Path(tmp) / 'test.ppm'
        with source.open('wb') as image:
            image.write(b'P6\n6000 4000\n255\n')
            pattern = [
                bytes(channel for x in range(6000) for channel in (
                    (x // 6 + y) % 256, (y * 3 + x // 13) % 256, (x // 5 ^ y) % 256
                ))
                for y in range(128)
            ]
            for y in range(4000):
                image.write(pattern[y % 128])
        for name, flags in [('lake-24MP.jpg', ['-progressive']), ('lake-24MP-seq.jpg', [])]:
            subprocess.run([encoder, '-quality', '87', *flags, '-outfile', TARGET / name, source],
                           check=True)

        if variants:
            # Re-encode only the entropy stream. All variants must
            # reproduce every pixel of the same non-repeating coastal photo.
            tran = encoder.with_name('jpegtran.exe')
            def schedule(step):
                scans = Path(tmp) / f'scans-{step}.txt'
                scans.write_text('0 1 2: 0 0 0 0;' + ''.join(
                    f'{component}: {i} {i+step-1} 0 0;' for component in range(3)
                    for i in range(1, 64, step)), encoding='ascii')
                return scans

            # 28 scans fit the x64 cursor limit, 64 must use the fallback.
            for name, options in [('progressive', ['-progressive']),
                                  ('restart', ['-progressive', '-restart', '4']),
                                  ('many', ['-scans', schedule(7)]),
                                  ('fallback', ['-scans', schedule(3)])]:
                subprocess.run([tran, *options, '-outfile', TARGET / f'coast-{name}.jpg',
                                TARGET / 'coast-24MP.jpg'], check=True)

            # Skip a JPEG comment that straddles the preview input boundary.
            photo = (TARGET / 'coast-progressive.jpg').read_bytes()
            comments = (b'\xff\xfe' + struct.pack('>H', 60002) + bytes(60000)) * 3
            (TARGET / 'coast-comments.jpg').write_bytes(photo[:2] + comments + photo[2:])

            # Legal table redefinitions extend the header beyond one page.
            i = photo.index(b'\xff\xdb')
            size = 2 + int.from_bytes(photo[i+2:i+4], 'big')
            tables = photo[i:i+size] * (4096 // size + 1)
            (TARGET / 'coast-tables.jpg').write_bytes(photo[:i] + tables + photo[i:])

            # An odd final MCU, a grayscale plane, and full-resolution
            # chroma with coefficients too wide for the compact modes.
            import random
            with source.open('wb') as image:
                image.write(b'P6\n3001 2003\n255\n')
                rng = random.Random(42)
                for y in range(2003):
                    line = pattern[y % 128][:3001 * 3] if y < 1700 else rng.randbytes(3001 * 3)
                    image.write(line)
            for label, options in [('gray', ['-grayscale']), ('444', ['-sample', '1x1']),
                                   ('422', ['-sample', '2x1'])]:
                for kind, flags in [('progressive', ['-progressive']), ('standard', [])]:
                    path = TARGET / f'odd-{label}-{kind}.jpg'
                    subprocess.run([encoder, '-quality', '98', *options, *flags,
                                    '-outfile', path, source], check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--encoder', type=Path,
                        default=ROOT / '.local' / 'jpeg-3.2.2' / 'bin' / 'cjpeg.exe')
    parser.add_argument('--variants', action='store_true', help='test additional progressive layouts')
    args = parser.parse_args()
    TARGET.mkdir(exist_ok=True, parents=True)
    png('icon.png', 192, 192)
    png('scroll.png', 1280, 16000)
    png('screen-4k.png', 3840, 2160)
    (TARGET / 'broken.jpg').write_bytes(bytes.fromhex('ffd8ffe000104a4600'))
    jpeg_pair(args.encoder, args.variants)


if __name__ == '__main__':
    main()
