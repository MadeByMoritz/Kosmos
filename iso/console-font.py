#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-MOL-1.0
"""console-font.py IN OUT: Terminus for the console, plus the half blocks the
logos are drawn with. No font of console-setup with western letters has them.
A font of 256 characters leaves the console all 16 colours, so the half
blocks take the place of two characters the installer does not use. Terminus
is under the OFL and reserves its name, hence the new one of the file."""

import gzip
import sys

SWAP = {"▒": ("▀", 0), "¬": ("▄", 1)}
data = bytearray(gzip.open(sys.argv[1]).read())
if data[:2] != b"\x36\x04" or data[2] & 1 or not data[2] & 2:
    sys.exit("not a PSF 1 font of 256 characters with a table")
height = data[3]
table = 4 + 256 * height
glyphs, start = [], table
for i in range(256):
    end = start
    while data[end:end + 2] != b"\xff\xff":
        end += 2
    glyphs.append(bytes(data[start:end]))
    start = end + 2
for old, (new, lower) in SWAP.items():
    n = next(i for i, g in enumerate(glyphs) if old.encode("utf-16-le") in [g[j:j + 2] for j in range(0, len(g), 2)])
    half = height // 2
    block = b"\x00" * half + b"\xff" * (height - half) if lower else b"\xff" * half + b"\x00" * (height - half)
    data[4 + n * height:4 + (n + 1) * height] = block
    glyphs[n] = new.encode("utf-16-le")
out = bytes(data[:table]) + b"".join(g + b"\xff\xff" for g in glyphs)
with open(sys.argv[2], "wb") as f:
    f.write(gzip.compress(out, mtime=0))
