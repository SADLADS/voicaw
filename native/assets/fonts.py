#!/usr/bin/env python3
"""Makes native/assets/fonts from the React app's own fonts (needs: pip install fonttools brotli).

Figtree comes as variable web fonts, split by alphabet; the native toolkit wants a plain font file
per weight. Italics are the upright letters slanted by a quarter, which is what Chrome shows, as
the React app loads no italic Figtree. Twemoji only changes format (see
client/scripts/patch-twemoji-font.py). Run after updating either: python3 native/assets/fonts.py"""
import tempfile
from pathlib import Path

from fontTools.merge import Merger
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

ROOT = Path(__file__).resolve().parents[2]
FIGTREE = ROOT / "node_modules/@fontsource-variable/figtree"
OUT = Path(__file__).resolve().parent / "fonts"
WEIGHTS = {400: "Regular", 500: "Medium", 600: "SemiBold", 700: "Bold", 800: "ExtraBold"}
SLANT = 0.25


def upright(weight):
    parts = []
    for alphabet in ("latin", "latin-ext"):
        font = TTFont(FIGTREE / f"files/figtree-{alphabet}-wght-normal.woff2")
        font = instantiateVariableFont(font, {"wght": weight})
        font.flavor = None
        part = Path(tempfile.gettempdir()) / f"voicaw-{alphabet}-{weight}.ttf"
        font.save(part)
        parts.append(part)
    merged = Merger().merge([str(part) for part in parts])
    for part in parts:
        part.unlink()
    return merged


def slant(font):
    glyphs = font.getGlyphSet()
    slanted = {}
    for name in font.getGlyphOrder():
        pen = TTGlyphPen(None)
        # Letters made of other letters are drawn out, so nothing is slanted twice.
        drawing = DecomposingRecordingPen(glyphs)
        glyphs[name].draw(drawing)
        drawing.replay(TransformPen(pen, (1, 0, SLANT, 1, 0, 0)))
        slanted[name] = pen.glyph()
    for name, glyph in slanted.items():
        font["glyf"][name] = glyph
        advance, _ = font["hmtx"][name]
        glyph.recalcBounds(font["glyf"])
        font["hmtx"][name] = (advance, getattr(glyph, "xMin", 0))


def save(font, weight, italic):
    style = WEIGHTS[weight] + (" Italic" if italic else "")
    file = f"Figtree-{style.replace(' ', '')}"
    names = {1: "Figtree", 2: style, 4: f"Figtree {style}", 6: file, 16: "Figtree", 17: style}
    font["name"].names = [n for n in font["name"].names if n.nameID in (0, 13, 14)]
    for name_id, text in names.items():
        font["name"].setName(text, name_id, 3, 1, 0x409)
    font["OS/2"].usWeightClass = weight
    font["OS/2"].fsSelection = (font["OS/2"].fsSelection & ~0b1100001) | (1 if italic else 0x40)
    font["head"].macStyle = 2 if italic else 0
    font["post"].italicAngle = -14 if italic else 0
    # The same file every time it's made.
    font["head"].modified = font["head"].created
    font.recalcTimestamp = False
    font.save(OUT / f"{file}.ttf")


OUT.mkdir(exist_ok=True)
for weight in WEIGHTS:
    save(upright(weight), weight, italic=False)
    if weight in (400, 600, 700):
        font = upright(weight)
        slant(font)
        save(font, weight, italic=True)
emoji = TTFont(ROOT / "client/src/assets/fonts/twemoji-voicaw.woff2", recalcTimestamp=False)
emoji.flavor = None
# The toolkit takes no font without an 'm' (GPUI 0.3, cosmic_text_system.rs load_family): this one
# is as empty as its space, and never drawn, as only emoji are set in this font.
for table in emoji["cmap"].tables:
    if table.isUnicode():
        table.cmap[ord("m")] = emoji.getBestCmap()[0xFE0F]
emoji.save(OUT / "Voicaw-Twemoji.ttf")
(OUT / "Figtree-LICENSE.txt").write_text((FIGTREE / "LICENSE").read_text())
(OUT / "Voicaw-Twemoji-LICENSE.txt").write_text((ROOT / "client/src/assets/fonts/twemoji-voicaw.LICENSE.txt").read_text())
