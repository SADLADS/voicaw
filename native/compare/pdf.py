#!/usr/bin/env python3
"""Page 1 of every PDF in a folder, drawn by us and by Poppler (pdftoppm): which differ, how many of ours
fail, how long they take. For after updating hayro. Mozilla's test PDFs are good ones:
  git clone --depth 1 --filter=blob:none --sparse https://github.com/mozilla/pdf.js FOLDER
  git -C FOLDER sparse-checkout set --no-cone '/test/pdfs/*.pdf'
  cargo build --release -p voicaw-pdf --bins --examples
  compare/pdf.py FOLDER/test/pdfs [a picture to put the ones that differ in, side by side]"""
import statistics
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

PAGE = Path(__file__).resolve().parent.parent / 'target/release/examples/page'
Image.MAX_IMAGE_PIXELS = None


def draw(path):
    said = subprocess.run([PAGE, path], capture_output=True, text=True).stdout.strip().split('\t')[-1]
    try:
        subprocess.run(['pdftoppm', '-r', '108', '-f', '1', '-l', '1', '-cropbox', '-singlefile', path, f'{path}.theirs'],
                       capture_output=True, timeout=15)
    except subprocess.TimeoutExpired:
        pass
    return path, said, difference(path)


def pictures(path):
    return [Path(f'{path}.{whose}.ppm') for whose in ('ours', 'theirs')]


def difference(path):
    """0 to 1: how far apart the worst hundredth of the page is. None if either didn't draw it."""
    if not all(picture.exists() for picture in pictures(path)):
        return None
    ours, theirs = (Image.open(picture).convert('L') for picture in pictures(path))
    if any(abs(a - b) > 4 for a, b in zip(ours.size, theirs.size)):
        return 1
    small = tuple(max(1, length // 6) for length in ours.size)
    ours, theirs = (np.asarray(picture.resize(small, Image.BOX), float) for picture in (ours, theirs))
    apart = np.sort(np.abs(ours - theirs).ravel())
    return apart[-max(1, apart.size // 100):].mean() / 255


def sheet(paths, into):
    width, height, across = 230, 230, 3
    picture = Image.new('RGB', (across * (2 * width + 14), -(-len(paths) // across) * (height + 16)), '#888')
    for i, path in enumerate(paths):
        x, y = i % across * (2 * width + 14), i // across * (height + 16)
        ImageDraw.Draw(picture).text((x, y), f'{Path(path).stem}: ours, Poppler', fill='white')
        for j, page in enumerate(pictures(path)):
            page = Image.open(page).convert('RGB')
            page.thumbnail((width, height))
            picture.paste(page, (x + j * (width + 2), y + 14))
    picture.save(into)


files = sorted(str(path) for path in Path(sys.argv[1]).glob('*.pdf'))
with ThreadPoolExecutor(3) as pool:
    done = list(pool.map(draw, files))
for i, what in enumerate(('opened', 'drawn'), 1):
    taken = sorted((int(said.split()[i]) / 1000, Path(path).stem) for path, said, _ in done if said.startswith('ok'))
    slowest = ', '.join(f'{name} {time:.0f}' for time, name in taken[:-6:-1])
    middle = statistics.median(time for time, _ in taken)
    print(f'{what}: {len(taken)}, in {middle:.0f} ms, 95 of 100 within {taken[len(taken) * 95 // 100][0]:.0f}, slowest {slowest}')
for path, said, _ in done:
    if not said.startswith('ok'):
        print(f'{Path(path).stem}: {said}')
differ = sorted((path for path in done if (path[2] or 0) > .25), key=lambda path: -path[2])
print(f'{len(differ)} differ:', *(f'{Path(path).stem} {apart:.2f}' for path, _, apart in differ))
if len(sys.argv) > 2:
    sheet([path for path, _, _ in differ], sys.argv[2])
for path in files:
    for picture in pictures(path):
        picture.unlink(missing_ok=True)
