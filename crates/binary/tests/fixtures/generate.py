"""Genera los archivos antiguos de prueba: escribe a mano un XLSX, DOCX y PPTX pequeños y los
pasa a .xls, .doc y .ppt con LibreOffice (perfil temporal, sin ventanas).
Uso: python3 -I generate.py [DESTINO]   (por defecto, esta carpeta)."""
import sys, os, zipfile, subprocess, tempfile, shutil
from html import escape

DEST = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.abspath(__file__)))
NS = 'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"'
REL = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships/'


def zipea(ruta, partes):
    with zipfile.ZipFile(ruta, 'w', zipfile.ZIP_DEFLATED) as z:
        for n, b in partes.items():
            z.writestr(n, b)


def col(c):
    s = ''
    c += 1
    while c:
        c, r = divmod(c - 1, 26)
        s = chr(65 + r) + s
    return s


def xlsx(ruta, hojas, estilos, cadenas, nombres='', extra=None):
    """hojas: lista de (nombre, xml interior, estado, rels)."""
    tipos = ['<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
             '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
             '<Default Extension="xml" ContentType="application/xml"/>'
             '<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>'
             '<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>'
             '<Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>']
    p = {}
    wb = [f'<?xml version="1.0" encoding="UTF-8"?><workbook {NS}><sheets>']
    wr = ['<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">']
    for i, (n, x, estado, rels) in enumerate(hojas, 1):
        st = f' state="{estado}"' if estado else ''
        wb.append(f'<sheet name="{n}" sheetId="{i}"{st} r:id="rId{i}"/>')
        wr.append(f'<Relationship Id="rId{i}" Type="{REL}worksheet" Target="worksheets/sheet{i}.xml"/>')
        tipos.append(f'<Override PartName="/xl/worksheets/sheet{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>')
        p[f'xl/worksheets/sheet{i}.xml'] = f'<?xml version="1.0" encoding="UTF-8"?><worksheet {NS}>{x}</worksheet>'
        if rels:
            p[f'xl/worksheets/_rels/sheet{i}.xml.rels'] = '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">' + rels + '</Relationships>'
    wb.append('</sheets>')
    if nombres:
        wb.append(f'<definedNames>{nombres}</definedNames>')
    wb.append('</workbook>')
    k = len(hojas)
    wr.append(f'<Relationship Id="rId{k+1}" Type="{REL}styles" Target="styles.xml"/><Relationship Id="rId{k+2}" Type="{REL}sharedStrings" Target="sharedStrings.xml"/></Relationships>')
    for n, (ct, b) in (extra or {}).items():
        p[n] = b
        tipos.append(f'<Override PartName="/{n}" ContentType="{ct}"/>')
    tipos.append('</Types>')
    p['[Content_Types].xml'] = ''.join(tipos)
    p['_rels/.rels'] = f'<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}officeDocument" Target="xl/workbook.xml"/></Relationships>'
    p['xl/workbook.xml'] = ''.join(wb)
    p['xl/_rels/workbook.xml.rels'] = ''.join(wr)
    p['xl/styles.xml'] = f'<?xml version="1.0" encoding="UTF-8"?><styleSheet {NS}>{estilos}</styleSheet>'
    sst = ''.join(f'<si>{c}</si>' if c.startswith('<r>') else f'<si><t xml:space="preserve">{escape(c, False)}</t></si>' for c in cadenas)
    p['xl/sharedStrings.xml'] = f'<?xml version="1.0" encoding="UTF-8"?><sst {NS} count="{len(cadenas)}" uniqueCount="{len(cadenas)}">{sst}</sst>'
    zipea(ruta, p)


ESTILOS = ('<numFmts count="2"><numFmt numFmtId="164" formatCode="0.000"/><numFmt numFmtId="165" formatCode="dd/mm/yyyy"/></numFmts>'
           '<fonts count="4"><font><sz val="10"/><name val="Arial"/></font><font><b/><sz val="12"/><color rgb="FFFF0000"/><name val="Arial"/></font>'
           '<font><i/><u/><sz val="10"/><name val="Times New Roman"/></font><font><strike/><sz val="14"/><color rgb="FF0000FF"/><name val="Arial"/></font></fonts>'
           '<fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill>'
           '<fill><patternFill patternType="solid"><fgColor rgb="FFFFFF00"/></patternFill></fill></fills>'
           '<borders count="2"><border><left/><right/><top/><bottom/><diagonal/></border>'
           '<border><left style="thin"><color rgb="FF000000"/></left><right style="medium"><color rgb="FFFF0000"/></right><top style="dashed"/><bottom style="double"/><diagonal/></border></borders>'
           '<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>'
           '<cellXfs count="8"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>'
           '<xf numFmtId="0" fontId="1" fillId="2" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1"/>'
           '<xf numFmtId="164" fontId="2" fillId="0" borderId="0" xfId="0" applyNumberFormat="1" applyFont="1"/>'
           '<xf numFmtId="165" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/>'
           '<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0" applyAlignment="1"><alignment horizontal="center" vertical="top" wrapText="1"/></xf>'
           '<xf numFmtId="10" fontId="3" fillId="0" borderId="0" xfId="0" applyNumberFormat="1" applyFont="1"/>'
           '<xf numFmtId="4" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1" applyAlignment="1"><alignment horizontal="right" indent="2"/></xf>'
           '<xf numFmtId="14" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/></cellXfs>'
           '<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles>')


def c(ref, v=None, s=0, t=None, f=None):
    a = f' s="{s}"' if s else ''
    a += f' t="{t}"' if t else ''
    x = f'<f>{f}</f>' if f else ''
    x += f'<v>{v}</v>' if v is not None else ''
    return f'<c r="{ref}"{a}>{x}</c>'


def libro_variado(ruta):
    cad = ['Nombre', 'Precio', 'Fecha', 'Manzana', 'Pera & uva <dulce>', 'Ñandú cigüeña €', '<r><t>Normal </t></r><r><rPr><b/><sz val="10"/><color rgb="FFFF0000"/><rFont val="Arial"/></rPr><t>negrita roja</t></r>', 'Texto largo que se ajusta en varias líneas de la celda', 'Total']
    filas = [
        '<row r="1">' + c('A1', 0, 1, 's') + c('B1', 1, 1, 's') + c('C1', 2, 1, 's') + c('D1', 6, 0, 's') + '</row>',
        '<row r="2">' + c('A2', 3, 0, 's') + c('B2', 1.5, 2) + c('C2', 45292, 3) + c('D2', 1, 0, 'b') + c('E2', '#DIV/0!', 0, 'e') + c('F2', 'web', 0, 'str') + '</row>',
        '<row r="3" ht="30" customHeight="1">' + c('A3', 4, 0, 's') + c('B3', -2.25, 2) + c('C3', 45000.5, 7) + c('D3', 0.125, 5) + c('E3', 1234567.891, 6) + c('F3', 'ir a Datos', 0, 'str') + '</row>',
        '<row r="4">' + c('A4', 5, 0, 's') + c('B4', 1e-7) + c('C4', 123456789012) + '</row>',
        '<row r="5" hidden="1">' + c('A5', 'oculta', 0, 'str', None) + '</row>',
        '<row r="6">' + c('A6', 8, 0, 's') + c('B6', None, 0, None, 'SUM(B2:B4)') + c('C6', None, 0, None, 'IF(B6&gt;0,"positivo","negativo")')
        + c('D6', None, 0, None, 'Datos!A1*2+Datos!B2') + c('E6', None, 0, None, 'CONCATENATE(A2," y ",A3)') + c('F6', None, 0, None, 'ROUND(PI(),3)') + '</row>',
        '<row r="7">' + c('A7', None, 0, None, 'VLOOKUP("Pera &amp; uva &lt;dulce&gt;",A2:B4,2,FALSE)') + c('B7', None, 0, None, 'IFERROR(1/0,"error")')
        + c('C7', None, 0, None, 'Impuesto*B2') + c('D7', None, 0, None, 'COUNTIF(B2:B4,"&gt;0")') + c('E7', None, 0, None, 'AVERAGE(B:B)') + c('F7', None, 0, None, 'SUMPRODUCT({1,2;3,4},{1,1;1,1})')
        + c('G7', None, 0, None, 'DATE(2024,2,29)-C2') + c('H7', None, 0, None, 'ISERROR(E2)') + c('I7', None, 0, None, '-B2^2%') + '</row>',
        '<row r="8">' + c('A8', 7, 4, 's') + c('B8', None, 0, None, "'Hoja con espacios'!A1&amp;\"!\"") + c('C8', None, 0, None, 'TEXT(C2,"dd/mm/yyyy")') + c('D8', None, 0, None, 'INDEX(A2:C4,2,1)') + '</row>',
    ]
    for r in range(10, 20):
        filas.append(f'<row r="{r}">' + c(f'A{r}', r) + c(f'B{r}', None, 0, None, f'A{r}*2') + c(f'C{r}', None, 0, None, f'B{r}+$A$10') + '</row>')
    x = ('<sheetViews><sheetView workbookViewId="0" tabSelected="1"><pane xSplit="1" ySplit="1" topLeftCell="B2" activePane="bottomRight" state="frozen"/></sheetView></sheetViews>'
         '<cols><col min="1" max="1" width="25" customWidth="1"/><col min="3" max="3" width="14" customWidth="1"/><col min="7" max="7" width="9" hidden="1" customWidth="1"/></cols>'
         '<sheetData>' + ''.join(filas) + '</sheetData>'
         '<mergeCells count="1"><mergeCell ref="A8:A9"/></mergeCells>'
         '<hyperlinks><hyperlink ref="F2" r:id="rId1"/><hyperlink ref="F3" location="Datos!A1"/></hyperlinks>'
         '<pageMargins left="0.5" right="0.5" top="0.75" bottom="0.75" header="0.3" footer="0.3"/><pageSetup paperSize="9" orientation="landscape"/>')
    rels = (f'<Relationship Id="rId1" Type="{REL}hyperlink" Target="https://example.com/a?b=1" TargetMode="External"/>'
            f'<Relationship Id="rId2" Type="{REL}comments" Target="../comments1.xml"/>')
    nota = ('<comments xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><authors><author>Ana</author></authors>'
            '<commentList><comment ref="B2" authorId="0"><text><t>Precio sin IVA</t></text></comment></commentList></comments>')
    datos = '<sheetData><row r="1">' + c('A1', 21) + c('B1', 2, 0, 's') + '</row><row r="2">' + c('A2', 1) + c('B2', 0.21) + '</row></sheetData>'
    esp = '<sheetData><row r="1">' + c('A1', 'hola', 0, 'str') + '</row></sheetData>'
    oculta = '<sheetData><row r="1">' + c('A1', 42) + '</row></sheetData>'
    hojas = [('Ventas', x, None, rels), ('Datos', datos, None, None), ('Hoja con espacios', esp, None, None), ('Oculta', oculta, 'hidden', None)]
    xlsx(ruta, hojas, ESTILOS, cad, '<definedName name="Impuesto">Datos!$B$2</definedName><definedName name="Lista" localSheetId="0">Ventas!$A$2:$A$4</definedName>',
         {'xl/comments1.xml': ('application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml', nota)})


def libro_grande(ruta, filas=65536, cols=10):
    o = ['<sheetData>']
    for r in range(1, filas + 1):
        o.append(f'<row r="{r}">' + ''.join(f'<c r="{col(k)}{r}"><v>{r * 10 + k + (0.5 if k % 2 else 0)}</v></c>' for k in range(cols)) + '</row>')
    o.append('</sheetData>')
    xlsx(ruta, [('Grande', ''.join(o), None, None)], ESTILOS, ['x'])


WNS = ('xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" '
       'xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" '
       'xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"')


def png(w, h, color):
    import zlib, struct
    fila = b'\x00' + bytes(color) * w
    datos = zlib.compress(fila * h)
    def trozo(t, d):
        return struct.pack('>I', len(d)) + t + d + struct.pack('>I', zlib.crc32(t + d) & 0xffffffff)
    return b'\x89PNG\r\n\x1a\n' + trozo(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0)) + trozo(b'IDAT', datos) + trozo(b'IEND', b'')


def docx(ruta, cuerpo, estilos='', numeracion=None, notas=None, finales=None, cabecera=None, pie=None, imagenes=None):
    tipos = ['<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
             '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
             '<Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/>'
             '<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>'
             '<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>']
    rels = [f'<Relationship Id="rIdE" Type="{REL}styles" Target="styles.xml"/>']
    p = {}
    def parte(n, tipo, ct, xml):
        p['word/' + n] = xml
        tipos.append(f'<Override PartName="/word/{n}" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.{ct}+xml"/>')
        rels.append(f'<Relationship Id="rId{tipo}" Type="{REL}{tipo}" Target="{n}"/>')
    if numeracion:
        parte('numbering.xml', 'numbering', 'numbering', f'<?xml version="1.0" encoding="UTF-8"?><w:numbering {WNS}>{numeracion}</w:numbering>')
    sep = lambda e: (f'<w:{e} w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:{e}>'
                     f'<w:{e} w:type="continuationSeparator" w:id="0"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:{e}>')
    if notas:
        parte('footnotes.xml', 'footnotes', 'footnotes', f'<?xml version="1.0" encoding="UTF-8"?><w:footnotes {WNS}>{sep("footnote")}{notas}</w:footnotes>')
    if finales:
        parte('endnotes.xml', 'endnotes', 'endnotes', f'<?xml version="1.0" encoding="UTF-8"?><w:endnotes {WNS}>{sep("endnote")}{finales}</w:endnotes>')
    if cabecera:
        parte('header1.xml', 'header', 'header', f'<?xml version="1.0" encoding="UTF-8"?><w:hdr {WNS}>{cabecera}</w:hdr>')
    if pie:
        parte('footer1.xml', 'footer', 'footer', f'<?xml version="1.0" encoding="UTF-8"?><w:ftr {WNS}>{pie}</w:ftr>')
    for i, b in enumerate(imagenes or [], 1):
        p[f'word/media/imagen{i}.png'] = b
        rels.append(f'<Relationship Id="rIdImg{i}" Type="{REL}image" Target="media/imagen{i}.png"/>')
    rels.append(f'<Relationship Id="rIdEnlace" Type="{REL}hyperlink" Target="https://example.com/doc" TargetMode="External"/>')
    tipos.append('</Types>')
    p['[Content_Types].xml'] = ''.join(tipos)
    p['_rels/.rels'] = f'<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}officeDocument" Target="word/document.xml"/></Relationships>'
    p['word/_rels/document.xml.rels'] = '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">' + ''.join(rels) + '</Relationships>'
    p['word/styles.xml'] = f'<?xml version="1.0" encoding="UTF-8"?><w:styles {WNS}>{estilos}</w:styles>'
    p['word/document.xml'] = f'<?xml version="1.0" encoding="UTF-8"?><w:document {WNS}><w:body>{cuerpo}</w:body></w:document>'
    zipea(ruta, p)


EST_W = ('<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Liberation Serif" w:hAnsi="Liberation Serif"/><w:sz w:val="24"/></w:rPr></w:rPrDefault></w:docDefaults>'
         '<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>'
         '<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/>'
         '<w:pPr><w:keepNext/><w:spacing w:before="240" w:after="120"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="36"/><w:color w:val="1F4E79"/></w:rPr></w:style>'
         '<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:pPr><w:outlineLvl w:val="1"/></w:pPr><w:rPr><w:b/><w:i/><w:sz w:val="28"/></w:rPr></w:style>'
         '<w:style w:type="character" w:styleId="Enfasis"><w:name w:val="Enfasis propio"/><w:rPr><w:i/><w:color w:val="C00000"/></w:rPr></w:style>')

NUM_W = ('<w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="•"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl>'
         '<w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="◦"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="1440" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum>'
         '<w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl>'
         '<w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="lowerLetter"/><w:lvlText w:val="%1.%2)"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="1440" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum>'
         '<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num><w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>')


def wp(texto='', ppr='', rpr=''):
    r = f'<w:r>{"<w:rPr>"+rpr+"</w:rPr>" if rpr else ""}<w:t xml:space="preserve">{escape(texto, False)}</w:t></w:r>' if texto else ''
    return f'<w:p>{"<w:pPr>"+ppr+"</w:pPr>" if ppr else ""}{r}</w:p>'


def run(texto, rpr=''):
    return f'<w:r>{"<w:rPr>"+rpr+"</w:rPr>" if rpr else ""}<w:t xml:space="preserve">{escape(texto, False)}</w:t></w:r>'


def doc_variado(ruta):
    celda = lambda t, tc='': f'<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/>{tc}</w:tcPr>{wp(t)}</w:tc>'
    borde = '<w:tblBorders><w:top w:val="single" w:sz="8" w:space="0" w:color="000000"/><w:left w:val="single" w:sz="8" w:space="0" w:color="000000"/><w:bottom w:val="single" w:sz="8" w:space="0" w:color="000000"/><w:right w:val="single" w:sz="8" w:space="0" w:color="000000"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="000000"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="000000"/></w:tblBorders>'
    tabla = (f'<w:tbl><w:tblPr><w:tblW w:w="9000" w:type="dxa"/>{borde}</w:tblPr><w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid>'
             '<w:tr>' + celda('Cabecera A', '<w:shd w:val="clear" w:color="auto" w:fill="FFFF00"/>') + celda('Cabecera B') + celda('Cabecera C') + '</w:tr>'
             '<w:tr><w:tc><w:tcPr><w:tcW w:w="6000" w:type="dxa"/><w:gridSpan w:val="2"/></w:tcPr>' + wp('Celda combinada') + '</w:tc>' + celda('C2', '<w:vMerge w:val="restart"/>') + '</w:tr>'
             '<w:tr>' + celda('A3') + celda('B3 ñ') + celda('', '<w:vMerge/>') + '</w:tr></w:tbl>')
    imagen = ('<w:r><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="952500" cy="476250"/><wp:docPr id="1" name="Imagen 1"/>'
              '<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="1" name="imagen1.png"/><pic:cNvPicPr/></pic:nvPicPr>'
              '<pic:blipFill><a:blip r:embed="rIdImg1"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="952500" cy="476250"/></a:xfrm>'
              '<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>')
    cuerpo = (wp('Título del documento', '<w:pStyle w:val="Heading1"/>')
              + '<w:p>' + run('Texto normal, ') + run('negrita', '<w:b/>') + run(', ') + run('cursiva', '<w:i/>') + run(', ') + run('subrayado', '<w:u w:val="single"/>')
              + run(', ') + run('rojo grande', '<w:color w:val="FF0000"/><w:sz w:val="32"/>') + run(', ') + run('tachado', '<w:strike/>') + run(' x') + run('2', '<w:vertAlign w:val="superscript"/>')
              + run(' H') + run('2', '<w:vertAlign w:val="subscript"/>') + run('O, ') + run('Arial', '<w:rFonts w:ascii="Arial" w:hAnsi="Arial"/>') + run(', ') + run('estilo propio', '<w:rStyle w:val="Enfasis"/>')
              + run(' y una nota') + '<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:footnoteReference w:id="1"/></w:r>' + run(' y otra final') + '<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:endnoteReference w:id="1"/></w:r>' + run('.') + '</w:p>'
              + wp('Centrado', '<w:jc w:val="center"/>') + wp('A la derecha', '<w:jc w:val="right"/>')
              + wp('Justificado con sangría: ' + 'lorem ipsum dolor sit amet ' * 8, '<w:spacing w:before="120" w:after="240" w:line="360" w:lineRule="auto"/><w:ind w:left="720" w:right="360" w:firstLine="567"/><w:jc w:val="both"/>')
              + wp('Primer punto', '<w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr>') + wp('Subpunto', '<w:numPr><w:ilvl w:val="1"/><w:numId w:val="1"/></w:numPr>')
              + wp('Uno', '<w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr>') + wp('Dos', '<w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr>') + wp('Dos a', '<w:numPr><w:ilvl w:val="1"/><w:numId w:val="2"/></w:numPr>')
              + wp('Sección 2', '<w:pStyle w:val="Heading2"/>')
              + tabla
              + '<w:p>' + run('Antes del tabulador') + '<w:r><w:tab/></w:r>' + run('después') + '<w:r><w:br/></w:r>' + run('nueva línea') + '</w:p>'
              + '<w:p><w:hyperlink r:id="rIdEnlace">' + run('un enlace', '<w:color w:val="0563C1"/><w:u w:val="single"/>') + '</w:hyperlink></w:p>'
              + '<w:p>' + imagen + '</w:p>'
              + '<w:p>' + run('Antes del salto') + '<w:r><w:br w:type="page"/></w:r>' + run('Página nueva') + '</w:p>'
              + '<w:p><w:pPr><w:sectPr><w:headerReference w:type="default" r:id="rIdheader"/><w:footerReference w:type="default" r:id="rIdfooter"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1417" w:right="1701" w:bottom="1417" w:left="1701" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr></w:pPr>' + run('Fin de la sección uno') + '</w:p>'
              + wp('Sección apaisada a dos columnas. ' + 'texto de relleno ' * 40)
              + '<w:sectPr><w:pgSz w:w="16838" w:h="11906" w:orient="landscape"/><w:pgMar w:top="1000" w:right="1000" w:bottom="1000" w:left="1000" w:header="500" w:footer="500" w:gutter="0"/><w:cols w:num="2" w:space="720"/></w:sectPr>')
    notas = '<w:footnote w:id="1"><w:p><w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:footnoteRef/></w:r>' + run(' Texto de la nota al pie.') + '</w:p></w:footnote>'
    finales = '<w:endnote w:id="1"><w:p><w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:endnoteRef/></w:r>' + run(' Texto de la nota final.') + '</w:p></w:endnote>'
    cab = wp('Encabezado de prueba', '<w:jc w:val="center"/>')
    pie = '<w:p><w:pPr><w:jc w:val="right"/></w:pPr>' + run('Página ') + '<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>' + run('1') + '<w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>'
    docx(ruta, cuerpo, EST_W, NUM_W, notas, finales, cab, pie, [png(40, 20, (30, 120, 200))])


def doc_grande(ruta, paginas=125):
    parrafos = []
    for i in range(paginas * 8):
        if i % 40 == 0:
            parrafos.append(wp(f'Capítulo {i // 40 + 1}', '<w:pStyle w:val="Heading1"/>'))
        parrafos.append('<w:p>' + run(f'Párrafo {i}: ') + run('texto con formato ', '<w:b/>') + run('lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. ' * 3) + '</w:p>')
    docx(ruta, ''.join(parrafos) + '<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1417" w:right="1701" w:bottom="1417" w:left="1701" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr>', EST_W)


PNS = ('xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" '
       'xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"')
TEMA = ('<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="T"><a:themeElements><a:clrScheme name="T">'
        '<a:dk1><a:srgbClr val="000000"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="1F497D"/></a:dk2><a:lt2><a:srgbClr val="EEECE1"/></a:lt2>'
        '<a:accent1><a:srgbClr val="4F81BD"/></a:accent1><a:accent2><a:srgbClr val="C0504D"/></a:accent2><a:accent3><a:srgbClr val="9BBB59"/></a:accent3>'
        '<a:accent4><a:srgbClr val="8064A2"/></a:accent4><a:accent5><a:srgbClr val="4BACC6"/></a:accent5><a:accent6><a:srgbClr val="F79646"/></a:accent6>'
        '<a:hlink><a:srgbClr val="0000FF"/></a:hlink><a:folHlink><a:srgbClr val="800080"/></a:folHlink></a:clrScheme>'
        '<a:fontScheme name="T"><a:majorFont><a:latin typeface="Liberation Sans"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont>'
        '<a:minorFont><a:latin typeface="Liberation Sans"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme>'
        '<a:fmtScheme name="T"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst>'
        '<a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst>'
        '<a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>'
        '<a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme>'
        '</a:themeElements></a:theme>')
GRUPO = '<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>'


def pptx(ruta, diapositivas, imagenes=None, ancho=9144000, alto=6858000):
    """`diapositivas`: lista de (árbol de formas, notas o None, relaciones extra)."""
    tipos = ['<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
             '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
             '<Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/>']
    ct = lambda n, t: tipos.append(f'<Override PartName="/ppt/{n}" ContentType="application/vnd.openxmlformats-officedocument.{t}+xml"/>')
    p = {}
    ct('presentation.xml', 'presentationml.presentation.main')
    ct('slideMasters/slideMaster1.xml', 'presentationml.slideMaster')
    ct('slideLayouts/slideLayout1.xml', 'presentationml.slideLayout')
    ct('theme/theme1.xml', 'theme')
    p['ppt/theme/theme1.xml'] = '<?xml version="1.0" encoding="UTF-8"?>' + TEMA
    p['ppt/slideMasters/slideMaster1.xml'] = (f'<?xml version="1.0" encoding="UTF-8"?><p:sldMaster {PNS}><p:cSld><p:spTree>{GRUPO}</p:spTree></p:cSld>'
        '<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>'
        '<p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>')
    p['ppt/slideMasters/_rels/slideMaster1.xml.rels'] = (f'<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        f'<Relationship Id="rId1" Type="{REL}slideLayout" Target="../slideLayouts/slideLayout1.xml"/><Relationship Id="rId2" Type="{REL}theme" Target="../theme/theme1.xml"/></Relationships>')
    p['ppt/slideLayouts/slideLayout1.xml'] = f'<?xml version="1.0" encoding="UTF-8"?><p:sldLayout {PNS} type="blank"><p:cSld><p:spTree>{GRUPO}</p:spTree></p:cSld></p:sldLayout>'
    p['ppt/slideLayouts/_rels/slideLayout1.xml.rels'] = f'<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}slideMaster" Target="../slideMasters/slideMaster1.xml"/></Relationships>'
    for i, b in enumerate(imagenes or [], 1):
        p[f'ppt/media/imagen{i}.png'] = b
    rels = [f'<Relationship Id="rId1" Type="{REL}slideMaster" Target="slideMasters/slideMaster1.xml"/>']
    ids = []
    for k, (arbol, notas, extra) in enumerate(diapositivas, 1):
        ct(f'slides/slide{k}.xml', 'presentationml.slide')
        p[f'ppt/slides/slide{k}.xml'] = f'<?xml version="1.0" encoding="UTF-8"?><p:sld {PNS}><p:cSld><p:spTree>{GRUPO}{arbol}</p:spTree></p:cSld></p:sld>'
        r = [f'<Relationship Id="rId1" Type="{REL}slideLayout" Target="../slideLayouts/slideLayout1.xml"/>'] + (extra or [])
        if notas:
            ct(f'notesSlides/notesSlide{k}.xml', 'presentationml.notesSlide')
            r.append(f'<Relationship Id="rIdN" Type="{REL}notesSlide" Target="../notesSlides/notesSlide{k}.xml"/>')
            p[f'ppt/notesSlides/notesSlide{k}.xml'] = (f'<?xml version="1.0" encoding="UTF-8"?><p:notes {PNS}><p:cSld><p:spTree>{GRUPO}'
                '<p:sp><p:nvSpPr><p:cNvPr id="2" name="Notas"/><p:cNvSpPr/><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:spPr/>'
                f'<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>{escape(notas, False)}</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:notes>')
            p[f'ppt/notesSlides/_rels/notesSlide{k}.xml.rels'] = f'<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}slide" Target="../slides/slide{k}.xml"/></Relationships>'
        p[f'ppt/slides/_rels/slide{k}.xml.rels'] = '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">' + ''.join(r) + '</Relationships>'
        rels.append(f'<Relationship Id="rIdS{k}" Type="{REL}slide" Target="slides/slide{k}.xml"/>')
        ids.append(f'<p:sldId id="{255 + k}" r:id="rIdS{k}"/>')
    rels.append(f'<Relationship Id="rIdT" Type="{REL}theme" Target="theme/theme1.xml"/>')
    p['ppt/presentation.xml'] = (f'<?xml version="1.0" encoding="UTF-8"?><p:presentation {PNS}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>'
        f'<p:sldIdLst>{"".join(ids)}</p:sldIdLst><p:sldSz cx="{ancho}" cy="{alto}"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>')
    p['ppt/_rels/presentation.xml.rels'] = '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">' + ''.join(rels) + '</Relationships>'
    tipos.append('</Types>')
    p['[Content_Types].xml'] = ''.join(tipos)
    p['_rels/.rels'] = f'<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}officeDocument" Target="ppt/presentation.xml"/></Relationships>'
    zipea(ruta, p)


def caja(i, nombre, x, y, w, h, parrafos, geom='rect', relleno=None, linea=None):
    sp = f'<a:solidFill><a:srgbClr val="{relleno}"/></a:solidFill>' if relleno else '<a:noFill/>'
    ln = f'<a:ln w="25400"><a:solidFill><a:srgbClr val="{linea}"/></a:solidFill></a:ln>' if linea else '<a:ln><a:noFill/></a:ln>'
    return (f'<p:sp><p:nvSpPr><p:cNvPr id="{i}" name="{nombre}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm>'
            f'<a:prstGeom prst="{geom}"><a:avLst/></a:prstGeom>{sp}{ln}</p:spPr><p:txBody><a:bodyPr wrap="square"/><a:lstStyle/>{parrafos}</p:txBody></p:sp>')


def ap(*runs, algn=None, viñeta=None, lvl=0):
    ppr = f'<a:pPr lvl="{lvl}"{f" algn=\"{algn}\"" if algn else ""}{" marL=\"342900\" indent=\"-342900\"" if viñeta else ""}>{f"<a:buFont typeface=\"Arial\"/><a:buChar char=\"{viñeta}\"/>" if viñeta else "<a:buNone/>"}</a:pPr>'
    return f'<a:p>{ppr}' + ''.join(runs) + '</a:p>'


def ar(t, sz=1800, b=False, i=False, u=False, color=None, fuente=None):
    rpr = f'<a:rPr lang="es-ES" sz="{sz}"{" b=\"1\"" if b else ""}{" i=\"1\"" if i else ""}{" u=\"sng\"" if u else ""}>'
    rpr += f'<a:solidFill><a:srgbClr val="{color}"/></a:solidFill>' if color else ''
    rpr += f'<a:latin typeface="{fuente}"/>' if fuente else ''
    return f'<a:r>{rpr}</a:rPr><a:t>{escape(t, False)}</a:t></a:r>'


def ppt_variado(ruta):
    d1 = (caja(2, 'Título', 457200, 274638, 8229600, 1143000, ap(ar('Presentación de prueba', 4400, b=True, color='1F497D'), algn='ctr'))
          + caja(3, 'Texto', 457200, 1600200, 8229600, 4525963,
                 ap(ar('Primer punto con ', 2800), ar('negrita', 2800, b=True), ar(' y ', 2800), ar('cursiva', 2800, i=True), viñeta='•')
                 + ap(ar('Segundo punto en rojo', 2400, color='FF0000'), viñeta='•', lvl=1)
                 + ap(ar('Subrayado y Courier', 2000, u=True, fuente='Liberation Mono'), algn='r')))
    d2 = (caja(2, 'Rectángulo', 914400, 914400, 2743200, 1371600, ap(ar('Caja azul', 2000, color='FFFFFF'), algn='ctr'), relleno='4F81BD', linea='000000')
          + caja(3, 'Elipse', 4572000, 914400, 2743200, 1828800, ap(ar('Elipse', 2000)), geom='ellipse', relleno='9BBB59')
          + '<p:pic><p:nvPicPr><p:cNvPr id="4" name="Imagen"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rIdImg"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>'
            '<p:spPr><a:xfrm><a:off x="914400" y="3657600"/><a:ext cx="1828800" cy="914400"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>')
    d3 = caja(2, 'Final', 457200, 2743200, 8229600, 1371600, ap(ar('Última diapositiva: año, ñandú, €', 3200), algn='ctr'))
    img = [f'<Relationship Id="rIdImg" Type="{REL}image" Target="../media/imagen1.png"/>']
    pptx(ruta, [(d1, 'Notas de la primera diapositiva', None), (d2, None, img), (d3, 'Notas finales', None)], [png(60, 30, (200, 60, 30))])


def sin_miniatura(ruta):
    """Pone a cero el flujo SummaryInformation (la miniatura de LibreOffice ocupa medio mega):
    git lo comprime a casi nada y al lector le da igual."""
    import struct
    b = bytearray(open(ruta, 'rb').read())
    ss = 1 << struct.unpack_from('<H', b, 30)[0]
    sec = lambda n: 512 + n * ss
    difat = [x for x in struct.unpack_from('<109I', b, 76) if x < 0xFFFFFFFA]
    fat = []
    for d in difat:
        fat += struct.unpack_from(f'<{ss // 4}I', b, sec(d))
    def cadena(n):
        v = []
        while n < len(fat) and len(v) <= len(fat):
            v.append(n)
            n = fat[n]
        return v
    for d in cadena(struct.unpack_from('<I', b, 48)[0]):
        for k in range(ss // 128):
            e = sec(d) + k * 128
            ln = struct.unpack_from('<H', b, e + 64)[0]
            nombre = b[e:e + max(ln - 2, 0)].decode('utf-16-le', 'replace')
            ini, tam = struct.unpack_from('<IQ', b, e + 116)
            if nombre == '\x05SummaryInformation' and tam >= 4096:
                for n in cadena(ini):
                    b[sec(n):sec(n) + ss] = bytes(ss)
    open(ruta, 'wb').write(b)


def lo(entrada, filtro, ext, perfil, salida):
    d = tempfile.mkdtemp(dir=perfil)
    subprocess.run(['timeout', '300', 'soffice', f'-env:UserInstallation=file://{perfil}/u', '--headless', '--convert-to', f'{ext}:{filtro}', '--outdir', d, entrada],
                   check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    f = os.path.join(d, os.path.splitext(os.path.basename(entrada))[0] + '.' + ext)
    shutil.move(f, salida)


if __name__ == '__main__':
    t = tempfile.mkdtemp(prefix='binario-', dir=os.environ.get('TMPDIR'))
    try:
        que = set(sys.argv[2:]) or {'hojas'}
        if 'hojas' in que:
            libro_variado(f'{t}/mixed.xlsx')
            shutil.copy(f'{t}/mixed.xlsx', f'{DEST}/mixed.xlsx')
            lo(f'{t}/mixed.xlsx', 'MS Excel 97', 'xls', t, f'{DEST}/mixed.xls')
        if 'textos' in que:
            doc_variado(f'{t}/mixed.docx')
            shutil.copy(f'{t}/mixed.docx', f'{DEST}/mixed.docx')
            lo(f'{t}/mixed.docx', 'MS Word 97', 'doc', t, f'{DEST}/mixed.doc')
        if 'presentaciones' in que:
            ppt_variado(f'{t}/mixed.pptx')
            shutil.copy(f'{t}/mixed.pptx', f'{DEST}/mixed.pptx')
            lo(f'{t}/mixed.pptx', 'MS PowerPoint 97', 'ppt', t, f'{DEST}/mixed.ppt')
            sin_miniatura(f'{DEST}/mixed.ppt')
        # What the generators above do not have, from flat OpenDocument files kept here.
        if 'flotantes' in que:
            lo(f'{DEST}/floating.fodt', 'MS Word 97', 'doc', t, f'{DEST}/floating.doc')
            lo(f'{DEST}/objects.fodp', 'MS PowerPoint 97', 'ppt', t, f'{DEST}/objects.ppt')
            sin_miniatura(f'{DEST}/objects.ppt')
        if 'textogrande' in que:
            doc_grande(f'{t}/grande.docx')
            lo(f'{t}/grande.docx', 'MS Word 97', 'doc', t, f'{DEST}/grande.doc')
        if 'grande' in que:
            libro_grande(f'{t}/grande.xlsx')
            lo(f'{t}/grande.xlsx', 'MS Excel 97', 'xls', t, f'{DEST}/grande.xls')
    finally:
        shutil.rmtree(t, ignore_errors=True)
