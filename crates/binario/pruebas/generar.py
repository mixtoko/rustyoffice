"""Genera los archivos antiguos de prueba: escribe a mano un XLSX, DOCX y PPTX pequeños y los
pasa a .xls, .doc y .ppt con LibreOffice (perfil temporal, sin ventanas).
Uso: python3 -I generar.py [DESTINO]   (por defecto, esta carpeta)."""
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
            libro_variado(f'{t}/variado.xlsx')
            shutil.copy(f'{t}/variado.xlsx', f'{DEST}/variado.xlsx')
            lo(f'{t}/variado.xlsx', 'MS Excel 97', 'xls', t, f'{DEST}/variado.xls')
        if 'grande' in que:
            libro_grande(f'{t}/grande.xlsx')
            lo(f'{t}/grande.xlsx', 'MS Excel 97', 'xls', t, f'{DEST}/grande.xls')
    finally:
        shutil.rmtree(t, ignore_errors=True)
