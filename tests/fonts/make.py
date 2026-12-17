import struct
import sys
import zlib

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import newTable
from fontTools.ttLib.tables.sbixGlyph import Glyph
from fontTools.ttLib.tables.sbixStrike import Strike


def shape(*outlines):
    pen = TTGlyphPen(None)
    for outline in outlines:
        pen.moveTo(outline[0])
        for point in outline[1:]:
            pen.lineTo(point)
        pen.closePath()
    return pen.glyph()


def square(left, bottom, right, top):
    return [(left, bottom), (left, top), (right, top), (right, bottom)]


def red_picture(side):
    def chunk(name, data):
        return struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))

    header = struct.pack(">IIBBBBB", side, side, 8, 6, 0, 0, 0)
    rows = (b"\0" + b"\xff\0\0\xff" * side) * side
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")


BELL = shape(
    [(100, 100), (100, 180), (200, 280), (200, 520), (300, 680), (430, 730), (430, 800), (570, 800), (570, 730), (700, 680), (800, 520), (800, 280), (900, 180), (900, 100)],
    [(400, 60), (600, 60), (560, 0), (440, 0)],
)

font = FontBuilder(1000, isTTF=True)
font.setupGlyphOrder([".notdef", "space", "bell", "wide", "picture"])
font.setupCharacterMap({0x20: "space", 0xE001: "bell", 0xE002: "wide", 0xE003: "picture"})
font.setupGlyf({".notdef": shape(square(0, 0, 500, 700)), "space": shape(), "bell": BELL, "wide": shape(square(0, 0, 2000, 800)), "picture": shape(square(0, 0, 400, 400))})
font.setupHorizontalMetrics({".notdef": (500, 0), "space": (250, 0), "bell": (1000, 100), "wide": (2000, 0), "picture": (1000, 0)})
font.setupHorizontalHeader(ascent=800, descent=-200)
font.setupNameTable({"familyName": "Loom Icons", "styleName": "Regular"})
font.setupOS2(sTypoAscender=800, sTypoDescender=-200, usWinAscent=800, usWinDescent=200)
font.setupPost()
strike = Strike(ppem=64, resolution=72)
strike.glyphs = {name: Glyph(glyphName=name) for name in font.font.getGlyphOrder()}
strike.glyphs["picture"] = Glyph(glyphName="picture", graphicType="png ", imageData=red_picture(64))
pictures = newTable("sbix")
pictures.version, pictures.flags, pictures.strikes = 1, 1, {64: strike}
font.font["sbix"] = pictures
font.font["head"].created = font.font["head"].modified = 0
font.font.recalcTimestamp = False
font.save(sys.argv[1])
