"""Draws the SAWT icon (a pen stroke swelling out of a straight line, with a nuqta) and writes PNG + ICO.
No dependencies: rasterised with signed distances and 4x supersampling.   usage: python scripts/icon.py"""
import math, struct, zlib
from pathlib import Path

OUT = Path(__file__).parent.parent / "src-tauri/icons"
GROUND, INK = (14, 26, 29), (60, 207, 192)


def pen():
    """The kashida as a chain of nib circles: (x, y, radius)."""
    pts = []
    for i in range(141):
        t = i / 140
        swell = math.sin(math.pi * t) ** 1.6
        y = 0.625 - 0.115 * math.sin(2 * math.pi * (t - 0.04)) * swell
        pts.append((0.15 + 0.70 * t, y, 0.016 + 0.050 * swell))
    return pts


PEN = pen()


def sample(x, y):
    r, q = 0.235, 0.5
    dx, dy = abs(x - 0.5) - (q - r), abs(y - 0.5) - (q - r)
    if math.hypot(max(dx, 0), max(dy, 0)) + min(max(dx, dy), 0) > r:
        return None
    if abs(x - 0.645) + abs(y - 0.30) < 0.098:
        return INK
    if 0.4 < y < 0.85 and any((x - a) ** 2 + (y - b) ** 2 < c * c for a, b, c in PEN if abs(x - a) < 0.07):
        return INK
    return GROUND


def render(n, ss=4):
    rows = bytearray()
    for j in range(n):
        rows.append(0)
        for i in range(n):
            acc = [0, 0, 0, 0]
            for b in range(ss):
                for a in range(ss):
                    c = sample((i + (a + .5) / ss) / n, (j + (b + .5) / ss) / n)
                    if c:
                        for k in range(3): acc[k] += c[k]
                        acc[3] += 1
            m = acc[3] or 1
            rows += bytes((acc[0] // m, acc[1] // m, acc[2] // m, acc[3] * 255 // (ss * ss)))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", n, n, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(bytes(rows), 9)) + chunk(b"IEND", b"")


sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
pngs = [render(n, 8 if n < 64 else 4) for n in sizes]
(OUT / "icon.png").write_bytes(pngs[-1])
head, body, off = struct.pack("<HHH", 0, 1, len(sizes)), b"", 6 + 16 * len(sizes)
for n, p in zip(sizes, pngs):
    head += struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(p), off + len(body))
    body += p
(OUT / "icon.ico").write_bytes(head + body)
