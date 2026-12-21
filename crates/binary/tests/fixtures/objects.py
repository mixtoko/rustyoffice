"""Workbook with charts, a picture, shapes, conditional formats and validations: writes in.xlsx, which
LibreOffice then converts to objects.xls (soffice --headless --convert-to xls)."""
import zipfile,struct,zlib
def png(w,h,c):
    raw=b''.join(b'\0'+bytes(c)*w for _ in range(h))
    ch=lambda t,d: struct.pack('>I',len(d))+t+d+struct.pack('>I',zlib.crc32(t+d))
    return b'\x89PNG\r\n\x1a\n'+ch(b'IHDR',struct.pack('>IIBBBBB',w,h,8,2,0,0,0))+ch(b'IDAT',zlib.compress(raw))+ch(b'IEND',b'')
R='http://schemas.openxmlformats.org/officeDocument/2006/relationships'
rows=[['Month','North','South'],['Jan',10,4],['Feb',20,8],['Mar',15,16],['Apr',30,12]]
def cell(r,c,v):
    a=chr(65+c)+str(r+1)
    return f'<c r="{a}" t="inlineStr"><is><t>{v}</t></is></c>' if isinstance(v,str) else f'<c r="{a}"><v>{v}</v></c>'
sd=''.join(f'<row r="{r+1}">'+''.join(cell(r,c,v) for c,v in enumerate(x))+'</row>' for r,x in enumerate(rows))
def ref(kind,f,vals):
    k='str' if kind=='s' else 'num'
    return f'<c:{k}Ref><c:f>{f}</c:f><c:{k}Cache>'+('<c:formatCode>General</c:formatCode>' if k=='num' else '')+f'<c:ptCount val="{len(vals)}"/>'+''.join(f'<c:pt idx="{i}"><c:v>{v}</c:v></c:pt>' for i,v in enumerate(vals))+f'</c:{k}Cache></c:{k}Ref>'
def ser(i,col,extra='',color=None,xy=False,after=''):
    v=[r[i+1] for r in rows[1:]]
    cat=ref('s',"Data!$A$2:$A$5",[r[0] for r in rows[1:]]) if not xy else ref('n',"Data!$B$2:$B$5",[r[1] for r in rows[1:]])
    sp=f'<c:spPr><a:solidFill><a:srgbClr val="{color}"/></a:solidFill></c:spPr>' if color else ''
    a,b=('xVal','yVal') if xy else ('cat','val')
    return f'<c:ser><c:idx val="{i}"/><c:order val="{i}"/><c:tx>{ref("s",f"Data!${col}$1",[rows[0][i+1]])}</c:tx>{sp}{extra}<c:{a}>{cat}</c:{a}><c:{b}>{ref("n",f"Data!${col}$2:${col}$5",v)}</c:{b}>{after}</c:ser>'
def ax(xy=False,title=''):
    t=f'<c:title><c:tx><c:rich><a:bodyPr/><a:p><a:r><a:t>{title}</a:t></a:r></a:p></c:rich></c:tx></c:title>' if title else ''
    x='valAx' if xy else 'catAx'
    return f'<c:{x}><c:axId val="1"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:crossAx val="2"/></c:{x}><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/><c:max val="40"/><c:min val="0"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:majorGridlines/>{t}<c:numFmt formatCode="0.00" sourceLinked="0"/><c:crossAx val="1"/><c:majorUnit val="10"/></c:valAx>'
def chart(title,plot):
    return f'<?xml version="1.0" encoding="UTF-8"?><c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="{R}"><c:chart><c:title><c:tx><c:rich><a:bodyPr/><a:p><a:r><a:rPr sz="1400" b="1"/><a:t>{title}</a:t></a:r></a:p></c:rich></c:tx></c:title><c:plotArea>{plot}</c:plotArea><c:legend><c:legendPos val="b"/></c:legend><c:plotVisOnly val="1"/></c:chart></c:chartSpace>'
AX='<c:axId val="1"/><c:axId val="2"/>'
trend='<c:trendline><c:trendlineType val="linear"/><c:dispRSqr val="1"/><c:dispEq val="0"/></c:trendline>'
lab='<c:dLbls><c:showLegendKey val="0"/><c:showVal val="1"/><c:showCatName val="0"/><c:showSerName val="0"/><c:showPercent val="0"/><c:showBubbleSize val="0"/></c:dLbls>'
charts=[
 chart('Bars',f'<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>{ser(0,"B",lab,"4472C4")}{ser(1,"C","","ED7D31")}<c:gapWidth val="80"/>{AX}</c:barChart>{ax(title="Units")}'),
 chart('Stacked',f'<c:barChart><c:barDir val="bar"/><c:grouping val="stacked"/>{ser(0,"B","","4472C4")}{ser(1,"C","","ED7D31")}<c:gapWidth val="50"/><c:overlap val="100"/>{AX}</c:barChart>{ax()}'),
 chart('Lines',f'<c:lineChart><c:grouping val="standard"/>{ser(0,"B",trend)}{ser(1,"C")}<c:marker val="1"/>{AX}</c:lineChart>{ax()}'),
 chart('Pie',f'<c:pieChart><c:varyColors val="1"/>{ser(0,"B")}</c:pieChart>'),
 chart('Points',f'<c:scatterChart><c:scatterStyle val="lineMarker"/>{ser(1,"C","",None,True)}{AX}</c:scatterChart>{ax(True)}'),
 chart('Area',f'<c:areaChart><c:grouping val="standard"/>{ser(0,"B","","70AD47")}{AX}</c:areaChart>{ax()}'),
]
def anchor(i,body):
    c,r=(4+(i%2)*6,1+(i//2)*14)
    return f'<xdr:twoCellAnchor><xdr:from><xdr:col>{c}</xdr:col><xdr:colOff>100000</xdr:colOff><xdr:row>{r}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>{c+5}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{r+13}</xdr:row><xdr:rowOff>50000</xdr:rowOff></xdr:to>{body}<xdr:clientData/></xdr:twoCellAnchor>'
gf=lambda i:f'<xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="{i+2}" name="C{i}"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="rId{i+1}"/></a:graphicData></a:graphic></xdr:graphicFrame>'
XF='<a:xfrm><a:off x="100000" y="1800000"/><a:ext cx="1500000" cy="700000"/></a:xfrm>'
def one(r,h,body): return f'<xdr:twoCellAnchor><xdr:from><xdr:col>0</xdr:col><xdr:colOff>100000</xdr:colOff><xdr:row>{r}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>2</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{r+h}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>{body}<xdr:clientData/></xdr:twoCellAnchor>'
pic='<xdr:pic><xdr:nvPicPr><xdr:cNvPr id="50" name="Pic" descr="Orange square"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="rId20"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr>'+XF+'<a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic>'
sp=lambda g,t,i:f'<xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="{i}" name="S{i}"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr>{XF}<a:prstGeom prst="{g}"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="CCE5FF"/></a:solidFill><a:ln w="19050"><a:solidFill><a:srgbClr val="003366"/></a:solidFill></a:ln></xdr:spPr><xdr:txBody><a:bodyPr/><a:p><a:r><a:t>{t}</a:t></a:r></a:p></xdr:txBody></xdr:sp>'
dr=f'<?xml version="1.0" encoding="UTF-8"?><xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="{R}">'+''.join(anchor(i,gf(i)) for i in range(len(charts)))+one(12,5,pic)+one(18,4,sp('ellipse','Oval text',60))+one(23,4,sp('rightArrow','Go',61))+'</xdr:wsDr>'
cf='<conditionalFormatting sqref="B2:C5"><cfRule type="cellIs" dxfId="0" priority="1" operator="greaterThan"><formula>14</formula></cfRule><cfRule type="expression" dxfId="1" priority="2"><formula>B2&lt;$C2</formula></cfRule></conditionalFormatting>'
dv='<dataValidations count="3"><dataValidation type="list" allowBlank="1" showInputMessage="1" showErrorMessage="1" errorTitle="Oops" error="Pick one" promptTitle="Hint" prompt="Yes or no" sqref="A8:A10"><formula1>"Yes,No,Maybe"</formula1></dataValidation><dataValidation type="whole" operator="between" showErrorMessage="1" sqref="B8:B10"><formula1>1</formula1><formula2>10</formula2></dataValidation><dataValidation type="list" sqref="C8"><formula1>$A$2:$A$5</formula1></dataValidation></dataValidations>'
ws=f'<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{R}"><sheetData>{sd}</sheetData>{cf}{dv}<drawing r:id="rId1"/></worksheet>'
st='<?xml version="1.0" encoding="UTF-8"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="1"><font><sz val="10"/><name val="Arial"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border/></borders><cellStyleXfs count="1"><xf/></cellStyleXfs><cellXfs count="1"><xf/></cellXfs><dxfs count="2"><dxf><font><b/><color rgb="FF9C0006"/></font><fill><patternFill><bgColor rgb="FFFFC7CE"/></patternFill></fill></dxf><dxf><font><i/></font><border><left style="thin"><color rgb="FF0000FF"/></left></border></dxf></dxfs></styleSheet>'
P='http://schemas.openxmlformats.org/package/2006/'
rel=lambda L:f'<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="{P}relationships">'+''.join(f'<Relationship Id="{i}" Type="{R}/{t}" Target="{g}"/>' for i,t,g in L)+'</Relationships>'
A='application/vnd.openxmlformats-officedocument.'
z=zipfile.ZipFile('in.xlsx','w',zipfile.ZIP_DEFLATED)
z.writestr('[Content_Types].xml',f'<?xml version="1.0" encoding="UTF-8"?><Types xmlns="{P}content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/xl/workbook.xml" ContentType="{A}spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="{A}spreadsheetml.styles+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="{A}spreadsheetml.worksheet+xml"/><Override PartName="/xl/drawings/drawing1.xml" ContentType="{A}drawing+xml"/>'+''.join(f'<Override PartName="/xl/charts/chart{i+1}.xml" ContentType="{A}drawingml.chart+xml"/>' for i in range(len(charts)))+'</Types>')
z.writestr('_rels/.rels',rel([('rId1','officeDocument','xl/workbook.xml')]))
z.writestr('xl/workbook.xml',f'<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{R}"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>')
z.writestr('xl/_rels/workbook.xml.rels',rel([('rId1','worksheet','worksheets/sheet1.xml'),('rId2','styles','styles.xml')]))
z.writestr('xl/styles.xml',st); z.writestr('xl/worksheets/sheet1.xml',ws)
z.writestr('xl/worksheets/_rels/sheet1.xml.rels',rel([('rId1','drawing','../drawings/drawing1.xml')]))
z.writestr('xl/drawings/drawing1.xml',dr)
z.writestr('xl/drawings/_rels/drawing1.xml.rels',rel([(f'rId{i+1}','chart',f'../charts/chart{i+1}.xml') for i in range(len(charts))]+[('rId20','image','../media/image1.png')]))
for i,c in enumerate(charts): z.writestr(f'xl/charts/chart{i+1}.xml',c)
z.writestr('xl/media/image1.png',png(40,30,(255,140,0)))
z.close()
