"""Text document with shapes of every kind: writes shapes.docx, which LibreOffice then converts to
shapes.odt (soffice --headless --convert-to odt)."""
import zipfile,struct,zlib,sys
def png(w,h,c):
    raw=b''.join(b'\0'+bytes(c)*w for _ in range(h))
    ch=lambda t,d: struct.pack('>I',len(d))+t+d+struct.pack('>I',zlib.crc32(t+d))
    return b'\x89PNG\r\n\x1a\n'+ch(b'IHDR',struct.pack('>IIBBBBB',w,h,8,2,0,0,0))+ch(b'IDAT',zlib.compress(raw))+ch(b'IEND',b'')
ns='xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"'
n=[0]
def xf(x,y,w,h,a=''): return f'<a:xfrm{a}><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm>'
def anchor(x,y,w,h,uri,g,inline=False):
    n[0]+=1
    gr=f'<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/{uri}">{g}</a:graphicData></a:graphic>'
    if inline: d=f'<w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{w}" cy="{h}"/><wp:docPr id="{n[0]}" name="S{n[0]}" descr="alt {n[0]}"/>{gr}</wp:inline></w:drawing>'
    else: d=f'<w:drawing><wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="{n[0]}" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>{x}</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>{y}</wp:posOffset></wp:positionV><wp:extent cx="{w}" cy="{h}"/><wp:wrapNone/><wp:docPr id="{n[0]}" name="S{n[0]}" descr="alt {n[0]}"/>{gr}</wp:anchor></w:drawing>'
    req='wpg' if 'Group' in uri else 'wps'
    return f'<w:r><mc:AlternateContent><mc:Choice Requires="{req}">{d}</mc:Choice></mc:AlternateContent></w:r>'
def sp(x,y,w,h,geo,fill,ln,text=None,rot='',body='anchor="ctr"',c=False):
    t='' if text is None else f'<wps:txbx><w:txbxContent>{text}</w:txbxContent></wps:txbx>'
    return f'<wps:wsp>{"<wps:cNvCnPr/>" if c else "<wps:cNvSpPr/>"}<wps:spPr>{xf(x,y,w,h,rot)}{geo}{fill}{ln}</wps:spPr>{t}<wps:bodyPr {body}/></wps:wsp>'
G=lambda p,a='':f'<a:prstGeom prst="{p}"><a:avLst>{a}</a:avLst></a:prstGeom>'
S=lambda c:f'<a:solidFill><a:srgbClr val="{c}"/></a:solidFill>'
L=lambda c,w=12700,x='':f'<a:ln w="{w}">{S(c)}{x}</a:ln>'
P=lambda t,rp='',pp='':f'<w:p><w:pPr>{pp}</w:pPr><w:r><w:rPr>{rp}</w:rPr><w:t>{t}</w:t></w:r></w:p>'
grad='<a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="FF0000"/></a:gs><a:gs pos="100000"><a:srgbClr val="FFFF00"/></a:gs></a:gsLst><a:lin ang="5400000" scaled="0"/></a:gradFill>'
W='wordprocessingShape'
E=1260000
b=''
b+='<w:p>'+anchor(0,200000,E,E//2,W,sp(0,0,E,E//2,G('ellipse'),S('88CC88'),L('006600',25400),P('In the ellipse','<w:b/><w:color w:val="FF0000"/>','<w:jc w:val="center"/>')+P('second')))
b+=anchor(1800000,200000,E,E//2,W,sp(0,0,E,E//2,G('roundRect','<a:gd name="adj" fmla="val 30000"/>'),grad,L('0000FF'),None,' rot="1800000"'))
b+=anchor(3600000,200000,E,E//2,W,sp(0,0,E,E//2,G('straightConnector1'),'',L('FF00FF',38100,'<a:prstDash val="dash"/><a:tailEnd type="triangle"/>'),None,' flipV="1"',c=True))+'<w:r><w:t>Anchor paragraph</w:t></w:r></w:p>'
b+=P('')*6
cust='<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="0" t="0" r="r" b="b"/><a:pathLst><a:path w="100" h="100"><a:moveTo><a:pt x="0" y="100"/></a:moveTo><a:cubicBezTo><a:pt x="20" y="0"/><a:pt x="80" y="0"/><a:pt x="100" y="100"/></a:cubicBezTo><a:close/></a:path></a:pathLst></a:custGeom>'
b+='<w:p>'+anchor(0,100000,E,E//2,W,sp(0,0,E,E//2,cust,S('AAAAFF'),L('000000')))
b+=anchor(1800000,100000,E,E//2,W,sp(0,0,E,E//2,G('star5'),S('FFD700'),L('996600'),P('Star')))
grp=f'<wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{E}" cy="{E}"/><a:chOff x="0" y="0"/><a:chExt cx="{E*2}" cy="{E*2}"/></a:xfrm></wpg:grpSpPr>'
grp+=sp(0,0,E,E,G('rect'),S('FFAAAA'),L('880000'),P('G text')).replace('<wps:cNvSpPr/>','<wps:cNvPr id="50" name="GA"/><wps:cNvSpPr/>')+sp(E,E,E,E,G('ellipse'),S('AAFFFF'),L('008888')).replace('<wps:cNvSpPr/>','<wps:cNvPr id="51" name="GB"/><wps:cNvSpPr/>')
grp+=f'<pic:pic><pic:nvPicPr><pic:cNvPr id="52" name="pp"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rId7"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr>{xf(E,0,E,E//2)}{G("rect")}</pic:spPr></pic:pic></wpg:wgp>'
b+=anchor(3600000,100000,E,E,'wordprocessingGroup',grp)+'<w:r><w:t>Group paragraph</w:t></w:r></w:p>'+P('')*7
b+='<w:p><w:r><w:t xml:space="preserve">Inline </w:t></w:r>'+anchor(0,0,E//2,E//4,W,sp(0,0,E//2,E//4,G('rightArrow'),S('00AA00'),'<a:ln><a:noFill/></a:ln>'),True)+'<w:r><w:t> after</w:t></w:r></w:p>'
b+='<w:p>'+anchor(500000,100000,E,E//2,W,sp(0,0,E,E//2,G('rect'),S('EEEEEE'),L('333333'),P('Rect text'),'', 'anchor="b" lIns="0" tIns="0" rIns="0" bIns="0"'))+'<w:r><w:t>Last</w:t></w:r></w:p>'
doc=f'<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {ns}><w:body>{b}<w:sectPr><w:pgSz w="11906" w:h="16838" w:w="11906"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="700" w:footer="700"/></w:sectPr></w:body></w:document>'.replace('w="11906" w:h','w:h',1)
z=zipfile.ZipFile(sys.argv[1],'w',zipfile.ZIP_DEFLATED)
z.writestr('[Content_Types].xml','<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>')
z.writestr('_rels/.rels','<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>')
z.writestr('word/_rels/document.xml.rels','<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId7" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/a.png"/></Relationships>')
z.writestr('word/media/a.png',png(8,4,(200,0,200)))
z.writestr('word/document.xml',doc)
