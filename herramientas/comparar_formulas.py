"""Calcula muchas fórmulas con RustyOffice y con LibreOffice y enseña las diferencias.
Uso: python3 -I comparar_formulas.py VOLCAR CARPETA"""
import csv, subprocess, sys, zipfile, pathlib, re, html
volcar, d = sys.argv[1], pathlib.Path(sys.argv[2])
NS = 'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"'
T = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships'
datos = [  # A numero, B texto, C fecha, D mezcla
    (3, 'pera', 45292, 10), (7.5, 'Manzana', 45350, 'x'), (-2, 'uva', 45410.75, True), (12, 'pera', 45500, 4),
    (0, 'kiwi', 45657, None), (7.5, 'melón', 45658, 2.25), (100, 'PERA', 45000, 'y'), (1.005, 'limón', 44986, -8)]
F = r'''SUM(A1:A8)|AVERAGE(A1:A8)|COUNT(A1:D8)|COUNTA(A1:D8)|COUNTBLANK(A1:D9)|MAX(A:A)|MIN(A1:A8)|PRODUCT(A1:A4)|MEDIAN(A1:A8)|MODE(A1:A8)
STDEV(A1:A8)|STDEVP(A1:A8)|VAR(A1:A8)|VARP(A1:A8)|LARGE(A1:A8,2)|SMALL(A1:A8,3)|RANK(7.5,A1:A8)|RANK(7.5,A1:A8,1)|PERCENTILE(A1:A8,0.3)|QUARTILE(A1:A8,3)
COUNTIF(B1:B8,"pera")|COUNTIF(B1:B8,"*a")|COUNTIF(A1:A8,">3")|COUNTIF(A1:A8,"<>7.5")|COUNTIF(D1:D8,"")|COUNTIF(D1:D8,"<>")|SUMIF(B1:B8,"pera",A1:A8)|SUMIF(A1:A8,">0")|AVERAGEIF(B1:B8,"p*",A1:A8)|COUNTIFS(B1:B8,"pera",A1:A8,">5")
SUMIFS(A1:A8,B1:B8,"pera",A1:A8,">5")|AVERAGEIFS(A1:A8,A1:A8,">0",A1:A8,"<20")|_xlfn.MAXIFS(A1:A8,B1:B8,"pera")|_xlfn.MINIFS(A1:A8,B1:B8,"pera")|SUMPRODUCT(A1:A8,A1:A8)|SUMPRODUCT((B1:B8="pera")*A1:A8)|SUMPRODUCT((MONTH(C1:C8)=1)*1)|SUMPRODUCT(--(A1:A8>3))|SUBTOTAL(9,A1:A8)|SUBTOTAL(103,B1:B8)
VLOOKUP("uva",B1:C8,2,FALSE)|VLOOKUP("nada",B1:C8,2,FALSE)|VLOOKUP("m*",B1:C8,1,FALSE)|HLOOKUP(3,A1:D3,2,FALSE)|MATCH("kiwi",B1:B8,0)|MATCH(5,H1:H5,1)|MATCH(5,I1:I5,-1)|INDEX(A1:D8,2,2)|INDEX(B1:B8,3)|SUM(INDEX(A1:D8,0,1))
LOOKUP(25,H1:H5,I1:I5)|LOOKUP(25,H1:I5)|VLOOKUP(35,H1:I5,2)|SUM(OFFSET(A1,1,0,3,1))|OFFSET(A1,2,1)|INDIRECT("B"&2)|SUM(INDIRECT("A1:A3"))|CHOOSE(2,"a","b")|ROWS(A1:C5)|COLUMNS(A1:C5)
ROUND(2.5,0)|ROUND(-2.5,0)|ROUND(1.005,2)|ROUND(1234,-2)|ROUNDUP(1.21,1)|ROUNDUP(-1.21,1)|ROUNDDOWN(-1.29,1)|TRUNC(-3.7)|INT(-3.7)|MOD(-7,3)
MOD(7,-3)|QUOTIENT(-7,2)|POWER(2,10)|2^-1|-2^2|SQRT(2)|SQRT(-1)|EXP(1)|LN(10)|LOG(8,2)
LOG10(1000)|PI()|SIN(1)|COS(1)|TAN(1)|ATAN2(1,2)|DEGREES(PI())|RADIANS(180)|FACT(5)|COMBIN(6,2)
GCD(12,18)|LCM(4,6)|CEILING(7.2,2)|FLOOR(7.2,2)|CEILING(-7.2,-2)|FLOOR(-7.2,-2)|CEILING(-7.2,2)|FLOOR(-7.2,2)|_xlfn.CEILING.MATH(-7.2)|_xlfn.FLOOR.MATH(-7.2)
MROUND(10,3)|MROUND(-10,3)|EVEN(3)|ODD(-2)|EVEN(-1)|SIGN(-4)|ABS(-4)|SUMSQ(1,2,3)|1/0|0.1+0.2-0.3
DATE(2024,2,30)|DATE(2024,14,1)|DATE(2024,1,-5)|YEAR(C2)|MONTH(C2)|DAY(C2)|WEEKDAY(C2)|WEEKDAY(C2,2)|WEEKNUM(C5)|WEEKNUM(C5,2)
_xlfn.ISOWEEKNUM(C5)|EDATE(45322,1)|EOMONTH(C1,1)|EDATE(C1,-13)|_xlfn.DAYS(C2,C1)|DAYS360(C1,C5)|DATEDIF(C1,C5,"m")|DATEDIF(C7,C5,"y")|DATEDIF(C7,C5,"ym")|YEARFRAC(C1,C4)
YEARFRAC(C7,C5,1)|YEARFRAC(C1,C4,3)|HOUR(C3)|MINUTE(0.52)|SECOND(0.5234)|TIME(14,30,15)|NETWORKDAYS(C1,C2)|WORKDAY(C1,10)|WORKDAY(C1,-10)|NETWORKDAYS(C1,C2,C1)
LEFT(B2,3)|RIGHT(B2,3)|MID(B2,2,3)|LEN(B6)|UPPER(B6)|LOWER(B7)|PROPER("hola QUE tal")|TRIM("  a   b ")|FIND("a",B2)|FIND("a",B2,3)
SEARCH("AN",B2)|SEARCH("m?n",B2)|REPLACE(B2,2,3,"--")|SUBSTITUTE(B2,"a","o")|SUBSTITUTE(B2,"a","o",2)|REPT("ab",3)|CONCATENATE(B1,"-",A1)|_xlfn.CONCAT(B1:B3)|_xlfn.TEXTJOIN(", ",TRUE,B1:B3,"",D5)|EXACT("a","A")
CHAR(65)|CODE("ñ")|CODE("€")|VALUE("12")|N("a")|T(3)|B1&A2|FIXED(1234.567,1)|FIXED(1234.567,1,TRUE)|ADDRESS(2,3)
ADDRESS(2,3,4)|IF(A1>2,"si","no")|IF(D5,1,2)|IF(A1>5,1)|IFERROR(1/0,"e")|_xlfn.IFNA(NA(),"n")|_xlfn.IFS(A1>5,1,A1>2,2)|_xlfn.SWITCH(A1,1,"a",3,"b","c")|AND(A1>1,A2>1)|OR(A1>5,A2>5)
NOT(TRUE)|_xlfn.XOR(TRUE,TRUE,TRUE)|ISBLANK(D5)|ISNUMBER(A1)|ISTEXT(B1)|ISERROR(1/0)|ISERR(NA())|ISNA(NA())|ISLOGICAL(D3)|ISEVEN(4)
PMT(0.05/12,360,200000)|FV(0.04,10,-100,-1000)|PV(0.05,10,-100)|NPER(0.01,-100,5000)|RATE(48,-200,8000)|IPMT(0.01,3,12,1000)|PPMT(0.01,3,12,1000)|NPV(0.1,A1:A4)|IRR(G1:G5)|EFFECT(0.05,12)
NOMINAL(0.05,12)|CORREL(H1:H5,I1:I5)|SLOPE(I1:I5,H1:H5)|INTERCEPT(I1:I5,H1:H5)|FORECAST(60,I1:I5,H1:H5)|SUM({1,2;3,4})|"a"<"B"|TRUE>5|A1=3|B1="PERA"
SUM(Otra!A1:A3)|Otra!A1*2|doble*2|SUM(zona)|SUM(1:1)|SUM(A1,"2",TRUE)|COUNT(1,"2",TRUE,"a")|MAX("a",1)|A1+D5|A1&D5
A1%|10%+1|5=5=TRUE|ROW()|COLUMN()|ROW(B3)|AVERAGE(D5)|MATCH("zz",B1:B8,0)|SUM(A1:A3,C1)|DATE(1900,1,1)'''
formulas = [x for l in F.splitlines() for x in l.split('|')]
def celda(r, v):
    if v is None: return ''
    if v is True: return f'<c r="{r}" t="b"><v>1</v></c>'
    if isinstance(v, str): return f'<c r="{r}" t="inlineStr"><is><t>{v}</t></is></c>'
    return f'<c r="{r}"><v>{v}</v></c>'
filas = []
flujo, hs, is_ = [-100, 30, 40, 50, 20], [10, 20, 30, 40, 50], [9, 8, 5, 3, 1]
for i in range(max(len(formulas), 8)):
    c = ''
    if i < 8: c += ''.join(celda('ABCD'[k] + str(i + 1), v) for k, v in enumerate(datos[i]))
    if i < 5: c += celda(f'G{i+1}', flujo[i]) + celda(f'H{i+1}', hs[i]) + celda(f'I{i+1}', is_[i])
    if i < len(formulas): c += f'<c r="K{i+1}"><f>{html.escape(formulas[i], quote=False)}</f></c>'
    filas.append(f'<row r="{i+1}">{c}</row>')
x = d / 'formulas.xlsx'
with zipfile.ZipFile(x, 'w') as z:
    z.writestr('[Content_Types].xml', '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>')
    R = '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
    z.writestr('_rels/.rels', f'{R}<Relationship Id="a" Type="{T}/officeDocument" Target="xl/workbook.xml"/></Relationships>')
    z.writestr('xl/workbook.xml', f'<workbook {NS} xmlns:r="{T}"><sheets><sheet name="Datos" sheetId="1" r:id="a"/><sheet name="Otra" sheetId="2" r:id="b"/></sheets><definedNames><definedName name="doble">Datos!$A$1*2</definedName><definedName name="zona">Otra!$A$1:$A$3</definedName></definedNames></workbook>')
    z.writestr('xl/_rels/workbook.xml.rels', f'{R}<Relationship Id="a" Type="{T}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="b" Type="{T}/worksheet" Target="worksheets/sheet2.xml"/></Relationships>')
    z.writestr('xl/worksheets/sheet1.xml', f'<worksheet {NS}><sheetData>{"".join(filas)}</sheetData></worksheet>')
    z.writestr('xl/worksheets/sheet2.xml', f'<worksheet {NS}><sheetData><row r="1"><c r="A1"><v>5</v></c></row><row r="2"><c r="A2"><v>6</v></c></row><row r="3"><c r="A3"><v>7</v></c></row></sheetData></worksheet>')
subprocess.run(['soffice', f'-env:UserInstallation=file://{d}/perfil', '--headless', '--convert-to', 'csv:Text - txt - csv (StarCalc):44,34,76,1,,3082,false,true,false,false,false,1', '--outdir', str(d), str(x)], check=True, capture_output=True, timeout=120)
subprocess.run([volcar, str(x), str(d)], check=True, capture_output=True)
lo = {i: r for i, r in enumerate(csv.reader(open(next(d.glob('formulas-*.csv')), encoding='utf-8')))}
of = {i: r for i, r in enumerate(csv.reader(open(d / '0.csv', encoding='utf-8')))}
def n(s):
    try: return float(s.replace(',', '.').replace('E+', 'e'))
    except ValueError: return None
dif = 0
for i, f in enumerate(formulas):
    a, b = lo[i][10], of[i][10]
    x1, x2 = n(a), n(b)
    if a == b or x1 is not None and x2 is not None and abs(x1 - x2) <= 1e-8 * max(1, abs(x1)): continue
    dif += 1
    print(f'{f:50} LibreOffice {a!r:28} RustyOffice {b!r}')
print(f'{len(formulas)} fórmulas, {dif} diferencias')
