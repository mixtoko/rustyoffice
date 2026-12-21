#!/usr/bin/env python3
"""Writes mixed.xlsb by hand, record by record: LibreOffice reads the format but does not write it.

What it holds: two sheets and a hidden one, every kind of cell, formulas (shared, of an array, to
other sheets, with names, with a newer function), fonts, fills, borders, number formats, merged
cells, widths, heights, frozen panes, a link, a note, a filter, page setup, names and a picture.
To check it: soffice --headless --convert-to xlsx mixed.xlsb
"""
import os
import struct
import zipfile
import zlib

DEST = os.path.dirname(os.path.abspath(__file__))
u8 = lambda *v: bytes(x & 0xFF for x in v)
u16 = lambda *v: b''.join(struct.pack('<H', x & 0xFFFF) for x in v)
u32 = lambda *v: b''.join(struct.pack('<I', x & 0xFFFFFFFF) for x in v)
f64 = lambda *v: b''.join(struct.pack('<d', x) for x in v)
wide = lambda s: u32(0xFFFFFFFF) if s is None else u32(len(s.encode('utf-16-le')) // 2) + s.encode('utf-16-le')


def rec(kind, data=b''):
    o = bytes([kind]) if kind < 128 else bytes([kind & 0x7F | 0x80, kind >> 7])
    n = len(data)
    while True:
        o += bytes([n & 0x7F | (0x80 if n > 127 else 0)])
        n >>= 7
        if not n:
            return o + data


def color(rgb=None, theme=None, tint=0):
    if rgb is not None:
        return u8(2 << 1 | 1, 0) + u16(tint) + bytes.fromhex(rgb) + b'\xff'
    if theme is not None:
        return u8(3 << 1, theme) + u16(tint) + bytes(4)
    return bytes(8)


# Tokens. Relative unless said otherwise: 0x4000 is the column, 0x8000 the row.
def ref(r, c, t=0x44, rel=0xC000):
    return u8(t) + u32(r) + u16(c | rel)


def area(r0, r1, c0, c1, t=0x25, rel=0xC000):
    return u8(t) + u32(r0, r1) + u16(c0 | rel, c1 | rel)


def func(i, n=None):
    return u8(0x41) + u16(i) if n is None else u8(0x42, n) + u16(i)


num = lambda n: u8(0x1E) + u16(n)
text = lambda s: u8(0x17) + u16(len(s)) + s.encode('utf-16-le')
formula = lambda main, extra=b'': u32(len(main)) + main + u32(len(extra)) + extra
span = lambda r0, r1, c0, c1: u32(r0, r1, c0, c1)


def workbook():
    o = rec(131) + rec(153, u32(0, 0) + wide('')) + rec(135) + rec(158, u32(0, 0, 20000, 10000, 600, 0, 1) + u8(0x78)) + rec(136) + rec(143)
    for i, (n, s) in enumerate([('Datos', 0), ('Hoja dos', 0), ('Oculta', 1)]):
        o += rec(156, u32(s, i + 1) + wide(f'rId{i + 1}') + wide(n))
    o += rec(144) + rec(353) + rec(357) + rec(362, u32(2) + u32(0, 1, 1) + u32(0, 0, 0)) + rec(354)
    o += rec(39, u32(0) + u8(0) + u32(-1) + wide('Total') + formula(u8(0x3A) + u16(1) + u32(5) + u16(1)) + wide(None))
    o += rec(39, u32(0x20) + u8(0) + u32(0) + wide('_xlnm.Print_Area') + formula(u8(0x3B) + u16(1) + u32(0, 20) + u16(0, 6)) + wide(None))
    # Name of a function newer than the format.
    o += rec(39, u32(3) + u8(0) + u32(-1) + wide('_xlfn.CONCAT') + formula(u8(0x1C, 0x1D)) + wide(None))
    return o + rec(132)


def styles():
    font = lambda size, flags=0, weight=400, col=color(theme=1), name='Calibri', under=0, scheme=0: rec(43, u16(size * 20, flags, weight, 0) + u8(under, 2, 0, 0) + col + u8(scheme) + wide(name))
    fonts = [font(11, scheme=2), font(14, 2, 700, color('C00000'), 'Arial', 1), font(11, col=color(theme=4, tint=-8192))]
    fill = lambda p, a=color(), b=color(): rec(45, u32(p) + a + b + u32(0) + f64(0, 0, 0, 0, 0) + u32(0))
    fills = [fill(0), fill(17), fill(1, color('FFE699'), color('FFFFFF')),
             rec(45, u32(40) + color() + color() + u32(0) + f64(90, 0, 0, 0, 0) + u32(2) + color('FFFFFF') + f64(0) + color('4472C4') + f64(1))]
    line = lambda s, c=color(): u8(s, 0) + c
    borders = [rec(46, u8(0) + line(0) * 5), rec(46, u8(0) + line(5, color('FF0000')) + line(1, color('00AA00')) + line(6) + line(4) + line(0))]
    xf = lambda fmt=0, f=0, fi=0, b=0, al=0, parent=0: rec(47, u16(parent, fmt, f, fi, b) + u32(al | 1 << 28) + u16(0))
    bottom = 2 << 19
    cells = [xf(al=bottom), xf(0, 1, 2, 1, 2 << 16 | 1 << 19 | 1 << 22), xf(164, al=bottom), xf(14, al=bottom), xf(9, 2, 3, al=bottom), xf(0, al=bottom | 45)]
    o = rec(278) + rec(615, u32(1)) + rec(44, u16(164) + wide('#,##0.00\\ "€";[Red]\\-#,##0.00\\ "€"')) + rec(616)
    for k, v in ((611, fonts), (603, fills), (613, borders)):
        o += rec(k, u32(len(v))) + b''.join(v) + rec(k + 1)
    o += rec(626, u32(1)) + xf(al=bottom, parent=0xFFFF) + rec(627) + rec(617, u32(len(cells))) + b''.join(cells) + rec(618)
    return o + rec(619, u32(1)) + rec(48, u32(0) + u16(1) + u8(0, 0) + wide('Normal')) + rec(620) + rec(279)


def strings():
    plain = lambda s: rec(19, u8(0) + wide(s))
    rich = rec(19, u8(1) + wide('Texto con rojo dentro') + u32(2) + u16(10, 1, 14, 0))
    v = [plain('Título combinado'), rich, plain(' espacios & <signos> '), plain('Año, ñandú, €')]
    return rec(159, u32(len(v), len(v))) + b''.join(v) + rec(160)


def row(r, height=300, flags=0, style=0):
    return rec(0, u32(r, style) + u16(height) + u8(0, flags, 0) + u32(0))


def sheet1():
    cell = lambda k, c, s, d: rec(k, u32(c, s) + d)
    fml = lambda k, c, s, v, f: cell(k, c, s, v + u16(0) + f)
    o = rec(129) + rec(147, u16(0x01C0) + u8(0) + color('00B050') + u32(-1, -1) + wide('')) + rec(148, span(0, 8, 0, 6))
    o += rec(133) + rec(137, u16(0x3D8) + u32(0, 0, 0) + u8(64, 0) + u16(0, 125, 0, 0, 0) + u32(0)) + rec(151, f64(1, 2) + u32(2, 1, 0) + u8(1)) + rec(138) + rec(134)
    o += rec(485, u32(-1) + u16(10, 300, 0) + u8(0, 0)) + rec(390) + rec(60, u32(0, 0, 20 * 256, 0) + u16(2)) + rec(60, u32(2, 3, 15 * 256, 0) + u16(2)) + rec(60, u32(5, 5, 12 * 256, 0) + u16(3)) + rec(391)
    o += rec(145)
    o += row(0, 600, 0x20) + cell(7, 0, 1, u32(0)) + cell(1, 1, 1, b'') + cell(1, 2, 1, b'')
    o += row(1) + cell(7, 0, 0, u32(1)) + rec(18, u32(0) + u32(2)) + cell(62, 3, 0, u8(1) + wide('En la celda') + u32(1) + u16(3, 1)) + cell(6, 4, 0, wide('suelta'))
    # Numbers: whole, over a hundred, real; a date, a percentage, logical and error.
    o += row(2) + cell(2, 0, 0, u32(12 << 2 | 2)) + cell(2, 1, 2, u32((-123456 << 2 | 3) & 0xFFFFFFFF)) + cell(5, 2, 0, f64(3.14159)) + cell(5, 3, 3, f64(45000)) + rec(13, u32(4) + u32(struct.unpack('<I', struct.pack('<d', 0.25)[4:])[0])) + cell(4, 5, 0, u8(1)) + cell(3, 6, 5, u8(7))
    # A shared formula in B4:B6: =A4*2 one row at a time.
    shared = ref(0, 0x3FFF, 0x4C) + num(2) + u8(0x05)
    for k in range(3):
        o += row(3 + k) + cell(2, 0, 0, u32((k + 1) << 2 | 2)) + fml(9, 1, 0, f64((k + 1) * 2), formula(u8(1) + u32(3), u32(1)))
        if k == 0:
            o += rec(427, span(3, 5, 1, 1) + formula(shared))
            o += fml(9, 2, 0, f64(12), formula(area(3, 5, 1, 1) + func(4, 1)))
            # =IF($A$4>0,"sí ""x""",'Hoja dos'!A1&Total)
            o += fml(8, 3, 0, wide('sí "x"'), formula(ref(3, 0, 0x44, 0) + num(0) + u8(0x0D) + u8(0x19, 2) + u16(9) + text('sí "x"') + u8(0x19, 8) + u16(3) + u8(0x5A) + u16(0) + u32(0) + u16(0xC000) + u8(0x23) + u32(1) + u8(0x08) + func(1, 3)))
        if k == 1:
            # {=SUM(A4:A6*{1;2;3})}
            o += fml(9, 2, 0, f64(14), formula(u8(1) + u32(4), u32(2)))
            o += rec(426, span(4, 4, 2, 2) + u8(0) + formula(area(3, 5, 0, 0, 0x65) + u8(0x60) + bytes(14) + u8(0x05) + func(4, 1), u32(3, 1) + b''.join(u8(0) + f64(x) for x in (1, 2, 3))))
            o += fml(10, 3, 0, u8(1), formula(area(0, 0xFFFFF, 0, 0) + func(4, 1) + num(10) + u8(0x0D)))
        if k == 2:
            o += fml(11, 2, 0, u8(0x0F), formula(text('a') + num(1) + u8(0x03)))
            o += fml(8, 3, 0, wide('ab'), formula(u8(0x23) + u32(3) + text('a') + text('b') + func(255, 3)))
    o += row(6, flags=0x10) + cell(7, 0, 0, u32(3)) + row(8, 300, 0x00) + cell(7, 0, 0, u32(3))
    o += rec(146) + rec(161, span(1, 6, 0, 4)) + rec(162) + rec(177, u32(1)) + rec(176, span(0, 0, 0, 2)) + rec(178)
    o += rec(494, span(6, 6, 0, 0) + wide('rId1') + wide(None) + wide('Ir a la web') + wide(None)) + rec(494, span(8, 8, 0, 0) + wide(None) + wide("'Hoja dos'!A1") + wide(None) + wide(None))
    o += rec(477, u16(9)) + rec(476, f64(0.5, 0.5, 1, 1, 0.3, 0.3)) + rec(478, u32(9, 100, 600, 600, 1, 1, 1, 0) + u16(2) + wide(None))
    o += rec(479, u16(0) + wide('&CDatos & más') + wide('&P de &N') + wide(None) * 4) + rec(480)
    return o + rec(550, wide('rId2')) + rec(551, wide('rId3')) + rec(130)


def sheet2(v):
    return rec(129) + rec(148, span(0, 0, 0, 0)) + rec(145) + row(0) + rec(5, u32(0, 0) + f64(v)) + rec(146) + rec(130)


def comments():
    return rec(628) + rec(630) + rec(632, wide('Ana')) + rec(631) + rec(633) + rec(635, u32(0) + span(2, 2, 0, 0) + bytes(16)) + rec(637, u8(1) + wide('Ojo con esto') + u32(1) + u16(0, 1)) + rec(636) + rec(634) + rec(629)


def png():
    part = lambda t, d: struct.pack('>I', len(d)) + t + d + struct.pack('>I', zlib.crc32(t + d))
    rows = b''.join(b'\0' + b''.join(bytes((x * 16, y * 16, 128)) for x in range(16)) for y in range(16))
    return b'\x89PNG\r\n\x1a\n' + part(b'IHDR', struct.pack('>IIBBBBB', 16, 16, 8, 2, 0, 0, 0)) + part(b'IDAT', zlib.compress(rows)) + part(b'IEND', b'')


H = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
R = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'


def rels(*v):
    return H + '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">' + ''.join(f'<Relationship Id="rId{i + 1}" Type="{R}/{k}" Target="{t}"{x}/>' for i, (k, t, x) in enumerate(v)) + '</Relationships>'


def main():
    M = 'application/vnd.ms-excel.'
    kinds = H + '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="bin" ContentType="application/vnd.ms-excel.sheet.binary.macroEnabled.main"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="vml" ContentType="application/vnd.openxmlformats-officedocument.vmlDrawing"/>'
    for n in (1, 2, 3):
        kinds += f'<Override PartName="/xl/worksheets/sheet{n}.bin" ContentType="{M}worksheet"/>'
    kinds += f'<Override PartName="/xl/styles.bin" ContentType="{M}styles"/><Override PartName="/xl/sharedStrings.bin" ContentType="{M}sharedStrings"/><Override PartName="/xl/comments1.bin" ContentType="{M}comments"/><Override PartName="/xl/drawings/drawing1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/></Types>'
    drawing = H + f'<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><xdr:oneCellAnchor><xdr:from><xdr:col>4</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>9</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx="914400" cy="914400"/><xdr:pic><xdr:nvPicPr><xdr:cNvPr id="2" name="Imagen 1"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip xmlns:r="{R}" r:embed="rId1"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic><xdr:clientData/></xdr:oneCellAnchor></xdr:wsDr>'
    vml = '<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:x="urn:schemas-microsoft-com:office:excel"><v:shapetype id="_x0000_t202" coordsize="21600,21600" o:spt="202" path="m,l,21600r21600,l21600,xe"/><v:shape id="_x0000_s1025" type="#_x0000_t202" style="position:absolute;margin-left:60pt;margin-top:2pt;width:108pt;height:59pt;visibility:hidden" fillcolor="#ffffe1"><x:ClientData ObjectType="Note"><x:Row>2</x:Row><x:Column>0</x:Column></x:ClientData></v:shape></xml>'
    ext = ' TargetMode="External"'
    parts = [
        ('[Content_Types].xml', kinds), ('_rels/.rels', rels(('officeDocument', 'xl/workbook.bin', ''))), ('xl/workbook.bin', workbook()),
        ('xl/_rels/workbook.bin.rels', rels(*[('worksheet', f'worksheets/sheet{n}.bin', '') for n in (1, 2, 3)], ('styles', 'styles.bin', ''), ('sharedStrings', 'sharedStrings.bin', ''))),
        ('xl/styles.bin', styles()), ('xl/sharedStrings.bin', strings()), ('xl/worksheets/sheet1.bin', sheet1()), ('xl/worksheets/sheet2.bin', sheet2(7)), ('xl/worksheets/sheet3.bin', sheet2(1)),
        ('xl/worksheets/_rels/sheet1.bin.rels', rels(('hyperlink', 'https://example.com/?a=1&amp;b=2', ext), ('drawing', '../drawings/drawing1.xml', ''), ('vmlDrawing', '../drawings/vmlDrawing1.vml', ''), ('comments', '../comments1.bin', ''), ('printerSettings', '../printerSettings/printerSettings1.bin', ''))),
        ('xl/comments1.bin', comments()), ('xl/drawings/drawing1.xml', drawing), ('xl/drawings/_rels/drawing1.xml.rels', rels(('image', '../media/image1.png', ''))),
        ('xl/drawings/vmlDrawing1.vml', vml), ('xl/media/image1.png', png()), ('xl/printerSettings/printerSettings1.bin', bytes(16)),
    ]
    with zipfile.ZipFile(f'{DEST}/mixed.xlsb', 'w', zipfile.ZIP_DEFLATED) as z:
        for n, b in parts:
            z.writestr(zipfile.ZipInfo(n, (2020, 1, 1, 0, 0, 0)), b, zipfile.ZIP_DEFLATED)


main()
