//! Pruebas de ida y vuelta ODS ↔ XLSX, leídas con el motor de `hoja`.
use super::{a_xlsx, de_xlsx};
use hoja::{Libro, Tipo};
use ooxml::Paquete;

const NS: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:of=\"urn:oasis:names:tc:opendocument:xmlns:of:1.2\" xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\" xmlns:calcext=\"urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0\" xmlns:tableooo=\"http://openoffice.org/2009/table\"";

/// ODS empaquetado con el contenido, los estilos y los ajustes que se den.
pub(super) fn ods(auto: &str, cuerpo: &str, estilos: &str, ajustes: &str) -> Vec<u8> {
    let c = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-content {NS} office:version=\"1.3\"><office:automatic-styles>{auto}</office:automatic-styles><office:body><office:spreadsheet>{cuerpo}</office:spreadsheet></office:body></office:document-content>");
    let s = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-styles {NS} office:version=\"1.3\"><office:styles><style:default-style style:family=\"table-cell\"><style:text-properties style:font-name=\"Liberation Sans\" fo:font-size=\"10pt\"/></style:default-style><style:style style:name=\"Default\" style:family=\"table-cell\"/>{estilos}</office:styles></office:document-styles>");
    let a = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-settings {NS}><office:settings>{ajustes}</office:settings></office:document-settings>");
    let mut q = Paquete::nuevo(&[("mimetype", "application/vnd.oasis.opendocument.spreadsheet"), ("content.xml", &c), ("styles.xml", &s), ("settings.xml", &a)]);
    q.escribir().unwrap()
}

pub(super) fn libro(xlsx: &[u8]) -> Libro {
    Libro::de_paquete(&mut Paquete::de_bytes(xlsx.to_vec()).unwrap(), &mut |_| {}).unwrap()
}

fn ver(l: &Libro, h: usize, celda: &str) -> String {
    let (f, c) = hoja::referencia(celda).unwrap();
    l.visible(&l.hojas[h], f, c)
}
fn formula(l: &Libro, h: usize, celda: &str) -> Option<String> {
    let (f, c) = hoja::referencia(celda).unwrap();
    l.hojas[h].formula(f, c)
}

const AUTO: &str = r##"
 <number:date-style style:name="N1"><number:day number:style="long"/><number:text>/</number:text><number:month number:style="long"/><number:text>/</number:text><number:year number:style="long"/></number:date-style>
 <number:percentage-style style:name="N2"><number:number number:decimal-places="2" number:min-decimal-places="2" number:min-integer-digits="1"/><number:text>%</number:text></number:percentage-style>
 <number:currency-style style:name="N3P0"><number:number number:decimal-places="2" number:min-decimal-places="2" number:min-integer-digits="1" number:grouping="true"/><number:text> </number:text><number:currency-symbol number:language="es" number:country="ES">€</number:currency-symbol></number:currency-style>
 <number:currency-style style:name="N3"><style:text-properties fo:color="#ff0000"/><number:text>-</number:text><number:number number:decimal-places="2" number:min-decimal-places="2" number:min-integer-digits="1" number:grouping="true"/><number:text> </number:text><number:currency-symbol number:language="es" number:country="ES">€</number:currency-symbol><style:map style:condition="value()&gt;=0" style:apply-style-name="N3P0"/></number:currency-style>
 <number:time-style style:name="N4" number:truncate-on-overflow="false"><number:hours/><number:text>:</number:text><number:minutes number:style="long"/></number:time-style>
 <style:style style:name="co1" style:family="table-column"><style:table-column-properties style:column-width="4cm"/></style:style>
 <style:style style:name="co2" style:family="table-column"><style:table-column-properties style:column-width="2.258cm"/></style:style>
 <style:style style:name="ro1" style:family="table-row"><style:table-row-properties style:row-height="1cm" style:use-optimal-row-height="false"/></style:style>
 <style:style style:name="ta1" style:family="table" style:master-page-name="Default"><style:table-properties table:display="true" tableooo:tab-color="#00ff00"/></style:style>
 <style:style style:name="ta2" style:family="table"><style:table-properties table:display="false"/></style:style>
 <style:style style:name="ce1" style:family="table-cell" style:parent-style-name="Default"><style:table-cell-properties fo:background-color="#ffff00" fo:border="0.06pt solid #000000" fo:wrap-option="wrap" style:vertical-align="middle" style:rotation-angle="90"/><style:paragraph-properties fo:text-align="center"/><style:text-properties fo:font-weight="bold" fo:color="#ff0000" style:text-underline-style="solid" fo:font-size="14pt"/></style:style>
 <style:style style:name="ce2" style:family="table-cell" style:parent-style-name="Default" style:data-style-name="N1"/>
 <style:style style:name="ce3" style:family="table-cell" style:parent-style-name="Default" style:data-style-name="N2"/>
 <style:style style:name="ce4" style:family="table-cell" style:parent-style-name="Default" style:data-style-name="N3"/>
 <style:style style:name="ce5" style:family="table-cell" style:parent-style-name="Default" style:data-style-name="N4"/>
 <style:style style:name="T1" style:family="text"><style:text-properties fo:font-style="italic"/></style:style>
"##;

const CUERPO: &str = r##"
<table:content-validations><table:content-validation table:name="val1" table:condition="of:cell-content-is-in-list(&quot;si&quot;;&quot;no&quot;)" table:allow-empty-cell="true" table:base-cell-address="Datos.D1"><table:error-message table:message-type="stop" table:title="Mal" table:display="true"><text:p>Elige si o no</text:p></table:error-message></table:content-validation></table:content-validations>
<table:table table:name="Datos" table:style-name="ta1" table:print-ranges="Datos.A1:Datos.D3">
 <table:table-column table:style-name="co1" table:default-cell-style-name="Default"/><table:table-column table:style-name="co2" table:number-columns-repeated="1023" table:default-cell-style-name="Default"/>
 <table:table-header-rows><table:table-row table:style-name="ro1"><table:table-cell table:style-name="ce1" office:value-type="string"><text:p>Hola <text:span text:style-name="T1">mundo</text:span></text:p></table:table-cell><table:table-cell office:value-type="float" office:value="3"/><table:table-cell table:formula="of:=SUM([.B1];[$Otra.A1])" office:value-type="float" office:value="5"/><table:table-cell table:content-validation-name="val1" office:value-type="string"><office:annotation><dc:creator>Ana</dc:creator><text:p>Nota</text:p></office:annotation><text:p>si</text:p></table:table-cell><table:table-cell table:number-columns-repeated="1020"/></table:table-row></table:table-header-rows>
 <table:table-row><table:table-cell table:style-name="ce2" office:value-type="date" office:date-value="2024-03-15"/><table:table-cell table:style-name="ce3" office:value-type="percentage" office:value="0.125"/><table:table-cell table:formula="of:=IF(ISERROR(1/0);TRUE();FALSE())" office:value-type="boolean" office:boolean-value="true"/><table:table-cell table:number-columns-spanned="2" table:number-rows-spanned="1" office:value-type="string"><text:p>comb</text:p></table:table-cell><table:covered-table-cell/><table:table-cell table:number-columns-repeated="1019"/></table:table-row>
 <table:table-row><table:table-cell table:style-name="ce4" office:value-type="currency" office:currency="EUR" office:value="-1234.5"/><table:table-cell table:style-name="ce5" office:value-type="time" office:time-value="PT36H30M00S"/><table:table-cell table:formula="of:=1/0" office:value-type="float" office:value="0" calcext:value-type="error"><text:p>#DIV/0!</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p><text:a xlink:href="https://example.com/">enlace</text:a></text:p></table:table-cell><table:table-cell table:formula="of:=Rango*2" office:value-type="float" office:value="6"/></table:table-row>
 <table:table-row table:number-rows-repeated="2"><table:table-cell office:value-type="string"><text:p>repe</text:p></table:table-cell><table:table-cell table:content-validation-name="val1"/></table:table-row>
 <table:table-row table:number-rows-repeated="1048570"><table:table-cell table:number-columns-repeated="1024"/></table:table-row>
 <calcext:conditional-formats><calcext:conditional-format calcext:target-range-address="Datos.B1:Datos.B10"><calcext:condition calcext:apply-style-name="Malo" calcext:value="&gt;2" calcext:base-cell-address="Datos.B1"/><calcext:condition calcext:apply-style-name="Malo" calcext:value="formula-is(MOD([.B1];2)=0)" calcext:base-cell-address="Datos.B1"/></calcext:conditional-format></calcext:conditional-formats>
</table:table>
<table:table table:name="Otra" table:style-name="ta1"><table:table-row><table:table-cell office:value-type="float" office:value="2"/><table:table-cell table:formula="of:=COM.MICROSOFT.IFS([.A1]&gt;1;&quot;a&quot;;TRUE();&quot;b&quot;)" office:value-type="string" office:string-value="a"><text:p>a</text:p></table:table-cell></table:table-row></table:table>
<table:table table:name="Oculta" table:style-name="ta2"><table:table-row><table:table-cell office:value-type="string"><text:p>x</text:p></table:table-cell></table:table-row></table:table>
<table:named-expressions><table:named-range table:name="Rango" table:base-cell-address="$Datos.$A$1" table:cell-range-address="$Datos.$B$1"/></table:named-expressions>
<table:database-ranges><table:database-range table:name="__Anonymous_Sheet_DB__0" table:target-range-address="Datos.A1:Datos.C3" table:display-filter-buttons="true"/></table:database-ranges>
"##;

const ESTILOS: &str = r##"<style:style style:name="Malo" style:family="table-cell" style:parent-style-name="Default"><style:table-cell-properties fo:background-color="#ffc7ce"/><style:text-properties fo:color="#9c0006"/></style:style>"##;

const AJUSTES: &str = r##"<config:config-item-set config:name="ooo:view-settings"><config:config-item-map-indexed config:name="Views"><config:config-item-map-entry><config:config-item-map-named config:name="Tables"><config:config-item-map-entry config:name="Datos"><config:config-item config:name="HorizontalSplitMode" config:type="short">2</config:config-item><config:config-item config:name="VerticalSplitMode" config:type="short">2</config:config-item><config:config-item config:name="HorizontalSplitPosition" config:type="int">1</config:config-item><config:config-item config:name="VerticalSplitPosition" config:type="int">1</config:config-item><config:config-item config:name="PositionRight" config:type="int">1</config:config-item><config:config-item config:name="PositionBottom" config:type="int">1</config:config-item></config:config-item-map-entry></config:config-item-map-named><config:config-item config:name="ActiveTable" config:type="string">Otra</config:config-item></config:config-item-map-entry></config:config-item-map-indexed></config:config-item-set>"##;

pub(super) fn ejemplo() -> Vec<u8> {
    ods(AUTO, CUERPO, ESTILOS, AJUSTES)
}

#[test]
fn ods_completo_a_xlsx() {
    let x = a_xlsx(&ejemplo()).unwrap();
    assert!(x.avisos.is_empty(), "{:?}", x.avisos);
    let l = libro(&x.bytes);
    assert_eq!(l.hojas.len(), 3);
    assert_eq!(l.hojas[0].nombre, "Datos");
    assert!(l.hojas[2].oculta && !l.hojas[0].oculta);
    assert_eq!(l.activa, 1);
    let h = &l.hojas[0];
    assert_eq!(ver(&l, 0, "A1"), "Hola mundo");
    assert_eq!(ver(&l, 0, "B1"), "3");
    assert_eq!(formula(&l, 0, "C1").as_deref(), Some("SUM(B1,Otra!A1)"));
    assert_eq!(ver(&l, 0, "C1"), "5");
    assert_eq!(ver(&l, 0, "A2"), "15/03/2024");
    assert_eq!(ver(&l, 0, "B2"), "12,50%");
    assert_eq!(ver(&l, 0, "C2"), "VERDADERO");
    assert_eq!(formula(&l, 0, "C2").as_deref(), Some("IF(ISERROR(1/0),TRUE(),FALSE())"));
    assert_eq!(ver(&l, 0, "A3"), "-1.234,50 €");
    assert_eq!(ver(&l, 0, "B3"), "36:30");
    assert_eq!(ver(&l, 0, "C3"), "#¡DIV/0!");
    assert_eq!(ver(&l, 0, "D3"), "enlace");
    assert_eq!(h.enlace(2, 3), Some("https://example.com/"));
    assert_eq!(formula(&l, 0, "E3").as_deref(), Some("Rango*2"));
    assert_eq!(ver(&l, 0, "A5"), "repe");
    assert_eq!(h.combinada(1, 3).map(|r| r.a1()), Some("D2:E2".into()));
    assert_eq!(h.comentarios.get(&(0, 3)).map(|s| s.contains("Nota")), Some(true));
    assert_eq!(h.fijas, (1, 1));
    assert!(h.filtro.is_some());
    assert_eq!(h.condicional.len(), 2);
    assert!(h.color_pestana.is_some());
    // Columna de 4 cm y fila de 1 cm.
    assert!((h.ancho.tam(0) - 151.).abs() < 2., "{}", h.ancho.tam(0));
    assert!((h.alto.tam(0) - 37.8).abs() < 1., "{}", h.alto.tam(0));
    // Estilo de A1: negrita, roja, 14 pt, fondo amarillo, centrada.
    let e = l.estilos.estilo(h.celda(0, 0).unwrap().estilo);
    let f = l.estilos.fuente(e);
    assert!(f.negrita && f.subrayado);
    assert_eq!(f.color, Some(0xFF0000));
    assert_eq!(f.tam, 14.);
    assert_eq!(e.relleno, Some(0xFFFF00));
    assert!(e.ajustar);
    assert_eq!(e.giro, 90);
    assert_eq!(l.ricos(h.celda(0, 0).unwrap()).map(|r| r.len()), Some(2));
    assert_eq!(ver(&l, 1, "B1"), "a");
    assert_eq!(formula(&l, 1, "B1").as_deref(), Some("_xlfn.IFS(A1>1,\"a\",TRUE(),\"b\")"));
    assert!(l.nombres.iter().any(|n| n.nombre == "Rango"));
    let (zonas, titulos) = l.zona_impresa(0);
    assert_eq!(zonas.first().map(|r| r.a1()), Some("A1:D3".into()));
    assert_eq!(titulos, Some((0, 0)));
    // La validación de lista llega al XLSX.
    let mut q = Paquete::de_bytes(x.bytes.clone()).unwrap();
    let s = String::from_utf8(q.parte("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert!(s.contains("<dataValidation type=\"list\" allowBlank=\"1\" showErrorMessage=\"1\" errorTitle=\"Mal\" error=\"Elige si o no\" sqref=\"D1 B4:B5\"><formula1>&quot;si,no&quot;</formula1>"), "{s}");
}

#[test]
fn repeticiones_enormes_no_cuestan() {
    let auto = r##"<style:style style:name="co1" style:family="table-column"><style:table-column-properties style:column-width="2cm"/></style:style><style:style style:name="ce1" style:family="table-cell"><style:table-cell-properties fo:background-color="#ff0000"/></style:style><style:style style:name="ro1" style:family="table-row"><style:table-row-properties style:row-height="0.6cm" style:use-optimal-row-height="false"/></style:style>"##;
    let cuerpo = r#"<table:table table:name="H"><table:table-column table:style-name="co1" table:number-columns-repeated="16384" table:default-cell-style-name="ce1"/>
      <table:table-row><table:table-cell office:value-type="float" office:value="1"/><table:table-cell table:style-name="Default" table:number-columns-repeated="16383"/></table:table-row>
      <table:table-row table:style-name="ro1" table:number-rows-repeated="1048575"><table:table-cell table:number-columns-repeated="16384"/></table:table-row></table:table>
      <table:table table:name="G"><table:table-row table:number-rows-repeated="1000000"><table:table-cell table:style-name="ce1" table:number-columns-repeated="16384"/></table:table-row><table:table-row><table:table-cell office:value-type="string"><text:p>fin</text:p></table:table-cell></table:table-row></table:table>"#;
    let t = std::time::Instant::now();
    let x = a_xlsx(&ods(auto, cuerpo, "", "")).unwrap();
    assert!(t.elapsed().as_secs_f64() < 2., "{:?}", t.elapsed());
    assert!(x.bytes.len() < 200_000, "{}", x.bytes.len());
    let l = libro(&x.bytes);
    assert_eq!(ver(&l, 0, "A1"), "1");
    // Las filas vacías de 0,6 cm pasan a ser el alto por defecto.
    assert!((l.hojas[0].alto.tam(5) - 22.7).abs() < 1., "{}", l.hojas[0].alto.tam(5));
    assert_eq!(ver(&l, 1, "A1000001"), "fin");
}

/// XLSX hecho a mano con lo más común.
pub(super) fn xlsx() -> Vec<u8> {
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let hoja1 = format!(
        r#"<worksheet xmlns="{M}" xmlns:r="{R}"><sheetPr><tabColor rgb="FF0000FF"/></sheetPr><sheetViews><sheetView tabSelected="1" workbookViewId="0"><pane xSplit="1" ySplit="2" topLeftCell="B3" activePane="bottomRight" state="frozen"/><selection pane="bottomRight" activeCell="C4" sqref="C4"/></sheetView></sheetViews><sheetFormatPr defaultRowHeight="15"/><cols><col min="1" max="1" width="20" customWidth="1"/><col min="3" max="4" width="5" hidden="1" customWidth="1"/></cols><sheetData>
<row r="1" ht="30" customHeight="1"><c r="A1" s="1" t="s"><v>0</v></c><c r="B1"><v>1.5</v></c><c r="C1"><f>SUM(B1:B3)*2</f><v>5.5</v></c><c r="D1" t="s"><v>1</v></c></row>
<row r="2"><c r="A2" s="2"><v>45366</v></c><c r="B2" s="3"><v>0.25</v></c><c r="C2" t="b"><v>1</v></c><c r="E2" t="e"><v>#N/A</v></c></row>
<row r="3"><c r="A3" t="inlineStr"><is><t>  dos  espacios</t></is></c><c r="B3"><f t="shared" ref="B3:B5" si="0">F3+1</f><v>1</v></c></row>
<row r="4" hidden="1"><c r="B4"><f t="shared" si="0"/><v>-1233.5</v></c><c r="F4" s="4"><v>-1234.5</v></c></row>
<row r="5"><c r="B5"><f t="shared" si="0"/><v>1</v></c><c r="C5" t="str"><f>_xlfn.CONCAT("a","b")</f><v>ab</v></c><c r="D5"><f>'Hoja dos'!A1+Total</f><v>3.5</v></c></row>
<row r="8"><c r="A8" s="5"><v>0.5</v></c></row>
</sheetData><autoFilter ref="A1:C5"/><mergeCells count="1"><mergeCell ref="A6:B7"/></mergeCells><conditionalFormatting sqref="B1:B5"><cfRule type="cellIs" dxfId="0" priority="1" operator="greaterThan"><formula>1</formula></cfRule><cfRule type="colorScale" priority="2"><colorScale><cfvo type="min"/><cfvo type="max"/><color rgb="FFF8696B"/><color rgb="FF63BE7B"/></colorScale></cfRule></conditionalFormatting><dataValidations count="1"><dataValidation type="list" allowBlank="1" showErrorMessage="1" sqref="G1:G4"><formula1>"uno,dos"</formula1></dataValidation></dataValidations><hyperlinks><hyperlink ref="D1" r:id="rId1"/></hyperlinks><pageMargins left="0.5" right="0.5" top="1" bottom="1" header="0.4" footer="0.4"/><pageSetup paperSize="9" orientation="landscape" scale="80"/><headerFooter><oddHeader>&amp;CInforme &amp;A</oddHeader><oddFooter>&amp;RPágina &amp;P de &amp;N</oddFooter></headerFooter></worksheet>"#
    );
    let hoja2 = format!(r#"<worksheet xmlns="{M}"><sheetData><row r="1"><c r="A1"><v>2</v></c></row></sheetData></worksheet>"#);
    let estilos = format!(
        r##"<styleSheet xmlns="{M}"><numFmts count="2"><numFmt numFmtId="164" formatCode="#,##0.00\ &quot;€&quot;;[Red]\-#,##0.00\ &quot;€&quot;"/><numFmt numFmtId="165" formatCode="[h]:mm"/></numFmts><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><i/><sz val="14"/><color rgb="FFFF0000"/><name val="Arial"/></font></fonts><fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor theme="4"/></patternFill></fill></fills><borders count="2"><border/><border><left style="thin"><color rgb="FF000000"/></left><right style="thin"><color rgb="FF000000"/></right><top style="thin"><color rgb="FF000000"/></top><bottom style="double"><color rgb="FF000000"/></bottom></border></borders><cellXfs count="6"><xf/><xf fontId="1" fillId="2" borderId="1" applyFont="1"><alignment horizontal="center" vertical="center" wrapText="1"/></xf><xf numFmtId="14"/><xf numFmtId="10"/><xf numFmtId="164"/><xf numFmtId="165"/></cellXfs><dxfs count="1"><dxf><font><b/><color rgb="FF9C0006"/></font><fill><patternFill><bgColor rgb="FFFFC7CE"/></patternFill></fill></dxf></dxfs></styleSheet>"##
    );
    let mut q = Paquete::nuevo(&[
        ("[Content_Types].xml", "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/></Types>"),
        ("_rels/.rels", &format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>")),
        ("xl/workbook.xml", &format!("<workbook xmlns=\"{M}\" xmlns:r=\"{R}\"><bookViews><workbookView activeTab=\"0\"/></bookViews><sheets><sheet name=\"Uno\" sheetId=\"1\" r:id=\"rId1\"/><sheet name=\"Hoja dos\" sheetId=\"2\" state=\"hidden\" r:id=\"rId2\"/></sheets><definedNames><definedName name=\"Total\">Uno!$B$1</definedName><definedName name=\"Tasa\" localSheetId=\"1\">'Hoja dos'!$A$1:$A$2</definedName><definedName name=\"_xlnm.Print_Area\" localSheetId=\"0\">Uno!$A$1:$D$5</definedName><definedName name=\"_xlnm.Print_Titles\" localSheetId=\"0\">Uno!$1:$1</definedName></definedNames></workbook>")),
        ("xl/_rels/workbook.xml.rels", &format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"{R}/worksheet\" Target=\"worksheets/sheet2.xml\"/><Relationship Id=\"rId3\" Type=\"{R}/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId4\" Type=\"{R}/sharedStrings\" Target=\"sharedStrings.xml\"/></Relationships>")),
        ("xl/worksheets/sheet1.xml", &hoja1),
        ("xl/worksheets/_rels/sheet1.xml.rels", &format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/hyperlink\" Target=\"https://example.com/\" TargetMode=\"External\"/><Relationship Id=\"rId2\" Type=\"{R}/comments\" Target=\"../comments1.xml\"/></Relationships>")),
        ("xl/comments1.xml", &format!("<comments xmlns=\"{M}\"><authors><author>Ana</author></authors><commentList><comment ref=\"B2\" authorId=\"0\"><text><t>Ojo aquí</t></text></comment></commentList></comments>")),
        ("xl/worksheets/sheet2.xml", &hoja2),
        ("xl/styles.xml", &estilos),
        ("xl/sharedStrings.xml", &format!("<sst xmlns=\"{M}\"><si><r><rPr><b/></rPr><t>Título</t></r><r><t xml:space=\"preserve\"> normal</t></r></si><si><t>web</t></si></sst>")),
    ]);
    q.escribir().unwrap()
}

fn comprobar_xlsx(l: &Libro) {
    assert_eq!(l.hojas.len(), 2);
    assert_eq!(l.hojas[1].nombre, "Hoja dos");
    assert!(l.hojas[1].oculta);
    let h = &l.hojas[0];
    assert_eq!(ver(l, 0, "A1"), "Título normal");
    assert_eq!(ver(l, 0, "B1"), "1,5");
    assert_eq!(formula(l, 0, "C1").as_deref(), Some("SUM(B1:B3)*2"));
    assert_eq!(ver(l, 0, "C1"), "5,5");
    assert_eq!(ver(l, 0, "A2"), "15/03/2024");
    assert_eq!(ver(l, 0, "B2"), "25,00%");
    assert_eq!(ver(l, 0, "C2"), "VERDADERO");
    assert_eq!(ver(l, 0, "E2"), "#N/D");
    assert_eq!(ver(l, 0, "A3"), "  dos  espacios");
    assert_eq!(formula(l, 0, "B4").as_deref(), Some("F4+1"));
    assert_eq!(formula(l, 0, "B5").as_deref(), Some("F5+1"));
    assert_eq!(ver(l, 0, "F4"), "-1.234,50 €");
    assert_eq!(formula(l, 0, "C5").as_deref(), Some("_xlfn.CONCAT(\"a\",\"b\")"));
    assert_eq!(ver(l, 0, "C5"), "ab");
    assert_eq!(formula(l, 0, "D5").as_deref(), Some("'Hoja dos'!A1+Total"));
    assert_eq!(ver(l, 0, "A8"), "12:00");
    assert_eq!(h.combinada(5, 0).map(|r| r.a1()), Some("A6:B7".into()));
    assert_eq!(h.enlace(0, 3), Some("https://example.com/"));
    assert!(h.comentarios.get(&(1, 1)).is_some_and(|c| c.contains("Ojo aquí")));
    assert_eq!(h.fijas, (2, 1));
    assert!(h.filtro.is_some());
    assert_eq!(h.condicional.len(), 2);
    assert_eq!(h.color_pestana, Some(0x0000FF));
    assert!((h.ancho.tam(0) - 140.).abs() < 2., "{}", h.ancho.tam(0));
    assert_eq!(h.ancho.tam(2), 0.);
    assert!((h.alto.tam(0) - 40.).abs() < 1., "{}", h.alto.tam(0));
    assert_eq!(h.alto.tam(3), 0.);
    let e = l.estilos.estilo(h.celda(0, 0).unwrap().estilo);
    let f = l.estilos.fuente(e);
    assert!(f.negrita && f.cursiva);
    assert_eq!((f.nombre.as_str(), f.tam, f.color), ("Arial", 14., Some(0xFF0000)));
    assert_eq!(e.relleno, Some(0x4472C4));
    assert!(e.ajustar);
    assert!(l.estilos.borde(e).aba.is_some());
    assert_eq!(l.ricos(h.celda(0, 0).unwrap()).map(|r| r.len()), Some(2));
    assert!(l.nombres.iter().any(|n| n.nombre == "Total"));
    // A name of one sheet only keeps its scope.
    assert!(l.nombres.iter().any(|n| n.nombre == "Tasa" && n.hoja == Some(1) && n.formula == "'Hoja dos'!$A$1:$A$2"), "{:?}", l.nombres);
    let (zonas, titulos) = l.zona_impresa(0);
    assert_eq!(zonas.first().map(|r| r.a1()), Some("A1:D5".into()));
    assert_eq!(titulos, Some((0, 0)));
    assert!(h.impresion.papel.0 > h.impresion.papel.1, "apaisado");
    assert!((h.impresion.escala - 0.8).abs() < 0.01);
    assert!(h.impresion.cabecera.contains("Informe &A"), "{}", h.impresion.cabecera);
    assert!(h.impresion.pie.contains("&P"), "{}", h.impresion.pie);
}

#[test]
fn xlsx_a_ods_y_vuelta() {
    let original = libro(&xlsx());
    comprobar_xlsx(&original);
    let o = de_xlsx(&xlsx()).unwrap();
    assert!(super::super::tipo(&o.bytes) == Some(crate::Tipo::Hoja));
    let x = a_xlsx(&o.bytes).unwrap();
    assert!(x.avisos.is_empty(), "{:?}", x.avisos);
    comprobar_xlsx(&libro(&x.bytes));
    // Y una segunda vuelta no cambia nada.
    let o2 = de_xlsx(&x.bytes).unwrap();
    let x2 = a_xlsx(&o2.bytes).unwrap();
    comprobar_xlsx(&libro(&x2.bytes));
}

#[test]
fn ods_a_xlsx_y_vuelta() {
    let x = a_xlsx(&ejemplo()).unwrap();
    let o = de_xlsx(&x.bytes).unwrap();
    assert!(o.avisos.is_empty(), "{:?}", o.avisos);
    let x2 = a_xlsx(&o.bytes).unwrap();
    let (a, b) = (libro(&x.bytes), libro(&x2.bytes));
    assert_eq!(a.hojas.len(), b.hojas.len());
    for (i, (ha, hb)) in a.hojas.iter().zip(&b.hojas).enumerate() {
        assert_eq!(ha.nombre, hb.nombre);
        assert_eq!(ha.oculta, hb.oculta);
        assert_eq!(ha.fijas, hb.fijas);
        assert_eq!(ha.combinadas, hb.combinadas);
        assert_eq!(ha.comentarios.len(), hb.comentarios.len());
        assert_eq!(ha.condicional.len(), hb.condicional.len(), "hoja {i}");
        for f in 0..8 {
            for c in 0..6 {
                assert_eq!(a.visible(ha, f, c), b.visible(hb, f, c), "hoja {i} celda {f},{c}");
                assert_eq!(ha.formula(f, c), hb.formula(f, c), "hoja {i} celda {f},{c}");
                if let (Some(x), Some(y)) = (ha.celda(f, c), hb.celda(f, c)) {
                    let (ea, eb) = (a.estilos.estilo(x.estilo), b.estilos.estilo(y.estilo));
                    let (fa, fb) = (a.estilos.fuente(ea), b.estilos.fuente(eb));
                    assert_eq!((fa.negrita, fa.color, fa.tam), (fb.negrita, fb.color, fb.tam), "hoja {i} celda {f},{c}");
                    assert_eq!(ea.relleno, eb.relleno);
                }
            }
        }
        assert!((ha.ancho.tam(0) - hb.ancho.tam(0)).abs() < 1.);
        assert!((ha.alto.tam(0) - hb.alto.tam(0)).abs() < 1.);
    }
}

#[test]
fn se_edita_y_se_guarda() {
    let x = a_xlsx(&ejemplo()).unwrap();
    let mut l = libro(&x.bytes);
    let mut e = hoja::edicion::Editor::nuevo(x.bytes.clone(), false).unwrap();
    e.escribir(&mut l, 0, vec![(9, 0, "nuevo".into()), (9, 1, "=B1*10".into())]).unwrap();
    let b = e.bytes(&l).unwrap();
    let o = de_xlsx(&b).unwrap();
    let l2 = libro(&a_xlsx(&o.bytes).unwrap().bytes);
    assert_eq!(ver(&l2, 0, "A10"), "nuevo");
    assert_eq!(formula(&l2, 0, "B10").as_deref(), Some("B1*10"));
    assert_eq!(ver(&l2, 0, "B10"), "30");
    assert_eq!(ver(&l2, 0, "A1"), "Hola mundo");
}

#[test]
fn fods_plano() {
    let c = format!(
        "<?xml version=\"1.0\"?><office:document {NS} office:mimetype=\"application/vnd.oasis.opendocument.spreadsheet\"><office:styles><style:style style:name=\"Default\" style:family=\"table-cell\"/></office:styles><office:automatic-styles>{AUTO}</office:automatic-styles><office:body><office:spreadsheet>{CUERPO}</office:spreadsheet></office:body></office:document>"
    );
    let x = a_xlsx(c.as_bytes()).unwrap();
    let l = libro(&x.bytes);
    assert_eq!(ver(&l, 0, "A2"), "15/03/2024");
    assert_eq!(formula(&l, 0, "C1").as_deref(), Some("SUM(B1,Otra!A1)"));
}

#[test]
fn entradas_rotas_no_revientan() {
    assert!(a_xlsx(b"").is_err());
    assert!(a_xlsx(b"no es nada").is_err());
    assert!(de_xlsx(b"PK\x03\x04roto").is_err());
    assert!(a_xlsx(&ods("", "<table:table table:name=\"A\"><table:table-row>", "", "")).is_err());
    let texto = ods("", "<text:p>hola</text:p>", "", "");
    let _ = a_xlsx(&texto);
    // Mutaciones al azar del ejemplo: ni pánicos ni cuelgues.
    let base = ejemplo();
    let xl = xlsx();
    let mut s = 0x2545_F491_4F6C_DD1Du64;
    let mut azar = |n: usize| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s % n as u64) as usize
    };
    for _ in 0..150 {
        for b in [&base, &xl] {
            let mut v = b.clone();
            for _ in 0..1 + azar(8) {
                let i = azar(v.len());
                v[i] = azar(256) as u8;
            }
            let _ = a_xlsx(&v);
            let _ = de_xlsx(&v);
        }
    }
    // Un content.xml descomprimido a mano con XML roto en medio de una celda.
    let roto = ods("", "<table:table table:name=\"A\"><table:table-row><table:table-cell office:value-type=\"float\" office:value=\"1e400\"/><table:table-cell table:number-columns-repeated=\"99999999999\"/><table:table-cell table:formula=\"of:=[.A1\"/></table:table-row></table:table>", "", "");
    let x = a_xlsx(&roto).unwrap();
    assert!(!x.avisos.is_empty());
    let _ = libro(&x.bytes);
}

/// 100.000 filas por 10 columnas: se mide en `--release` con `cargo test -p odf --release -- --ignored rendimiento --nocapture`.
#[test]
#[ignore]
fn rendimiento() {
    let mut c = String::from("<table:table table:name=\"Datos\">");
    for f in 0..100_000 {
        c.push_str("<table:table-row>");
        for k in 0..10 {
            match k {
                0 => c.push_str(&format!("<table:table-cell office:value-type=\"string\"><text:p>fila {f}</text:p></table:table-cell>")),
                9 => c.push_str(&format!("<table:table-cell table:formula=\"of:=SUM([.B{0}:.I{0}])\" office:value-type=\"float\" office:value=\"{1}\"/>", f + 1, f * 8)),
                _ => c.push_str(&format!("<table:table-cell office:value-type=\"float\" office:value=\"{}\"/>", f + k)),
            }
        }
        c.push_str("</table:table-row>");
    }
    c.push_str("</table:table>");
    let o = ods("", &c, "", "");
    drop(c);
    println!("ODS: {} bytes", o.len());
    // Memoria: pico de cada paso por encima de lo que había al empezarlo (Linux).
    let mem = |k: &str| -> f64 {
        let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        s.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok()).unwrap_or(0.) / 1024.
    };
    let reiniciar = || {
        let _ = std::fs::write("/proc/self/clear_refs", "5");
        mem("VmRSS:")
    };
    let base = reiniciar();
    let t = std::time::Instant::now();
    let x = a_xlsx(&o).unwrap();
    let t1 = t.elapsed();
    println!("ODS→XLSX {t1:?} ({} bytes), pico +{:.0} MB", x.bytes.len(), mem("VmHWM:") - base);
    let base = reiniciar();
    let t = std::time::Instant::now();
    let l = libro(&x.bytes);
    let t2 = t.elapsed();
    println!("abrir con hoja {t2:?}, pico +{:.0} MB", mem("VmHWM:") - base);
    assert_eq!(l.hojas[0].num_celdas(), 1_000_000);
    drop(l);
    let base = reiniciar();
    let t = std::time::Instant::now();
    let o2 = de_xlsx(&x.bytes).unwrap();
    println!("XLSX→ODS {:?} ({} bytes), pico +{:.0} MB", t.elapsed(), o2.bytes.len(), mem("VmHWM:") - base);
    // Only meaningful in a release build run on its own; other tests running alongside skew it.
    if !cfg!(debug_assertions) {
        assert!(t1.as_secs_f64() + t2.as_secs_f64() < 1.5);
    }
    let _ = Tipo::Num;
}

/// LibreOffice abre los ODS que se escriben y ve lo mismo. Lento (arranca soffice): se lanza con
/// `cargo test -p odf -- --ignored libreoffice`. Usa un perfil temporal propio y nunca abre ventanas.
#[test]
#[ignore]
fn libreoffice_abre_los_ods() {
    let dir = std::env::var("ODF_TMP").unwrap_or_else(|_| format!("{}/.cache/rustyoffice-tests/odf-lo-{}", std::env::var("HOME").unwrap_or_default(), std::process::id()));
    let dir = std::path::PathBuf::from(dir);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sal")).unwrap();
    let perfil = format!("file://{}", dir.join("perfil").display());
    let soffice = |formato: &str, entradas: &[std::path::PathBuf]| {
        std::process::Command::new("timeout")
            .args(["120", "soffice", &format!("-env:UserInstallation={perfil}"), "--headless", "--norestore", "--convert-to", formato, "--outdir"])
            .arg(dir.join("sal"))
            .args(entradas)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
    };
    // Un ODS hecho por LibreOffice a partir de un XLSX.
    std::fs::write(dir.join("hecho_por_lo.xlsx"), xlsx()).unwrap();
    let Ok(st) = soffice("ods", &[dir.join("hecho_por_lo.xlsx")]) else {
        eprintln!("sin soffice: se salta");
        return;
    };
    assert!(st.success(), "soffice falló");
    let ods_lo = std::fs::read(dir.join("sal/hecho_por_lo.ods")).unwrap();
    // Los ODS escritos aquí; LibreOffice los pasa a XLSX y se comparan con lo que se le dio.
    let casos = [("de_xlsx", xlsx()), ("de_ods", a_xlsx(&ejemplo()).unwrap().bytes)];
    let mut entradas = vec![dir.join("sal/hecho_por_lo.ods")];
    for (n, x) in &casos {
        std::fs::write(dir.join(format!("{n}.ods")), de_xlsx(x).unwrap().bytes).unwrap();
        entradas.push(dir.join(format!("{n}.ods")));
    }
    assert!(soffice("xlsx", &entradas).unwrap().success(), "soffice falló");
    let mut pares = vec![];
    for (n, x) in &casos {
        let b = std::fs::read(dir.join("sal").join(format!("{n}.xlsx"))).unwrap_or_else(|_| panic!("LibreOffice no convirtió {n}.ods"));
        pares.push((n.to_string(), libro(x), libro(&b)));
    }
    // El ODS de LibreOffice traducido aquí frente al XLSX que saca él mismo.
    let x = a_xlsx(&ods_lo).unwrap();
    pares.push(("ods_de_lo".into(), libro(&x.bytes), libro(&std::fs::read(dir.join("sal/hecho_por_lo.xlsx")).unwrap())));
    for (n, a, lo) in &pares {
        assert_eq!(a.hojas.len(), lo.hojas.len(), "{n}");
        for (i, (ha, hb)) in a.hojas.iter().zip(&lo.hojas).enumerate() {
            assert_eq!(ha.nombre, hb.nombre);
            assert_eq!(ha.oculta, hb.oculta, "{n} hoja {i}");
            assert_eq!(ha.combinadas, hb.combinadas, "{n} hoja {i}");
            assert_eq!(ha.comentarios.len(), hb.comentarios.len(), "{n} hoja {i}");
            for f in 0..8 {
                for c in 0..7 {
                    let (va, vb) = (a.visible(ha, f, c), lo.visible(hb, f, c));
                    assert_eq!(va, vb, "{n} hoja {i} celda {}", hoja::Rango::una(f, c).a1());
                    // LibreOffice escribe TRUE() y quita prefijos; se comparan sin espacios ni `_xlfn.`.
                    let limpia = |s: Option<String>| s.map(|s| s.replace("_xlfn.", "").replace(' ', ""));
                    // En los textos con formato LibreOffice saca la letra de la celda de los tramos; los enlaces los pinta él.
                    if let Some((x, y)) = ha.celda(f, c).zip(hb.celda(f, c)).filter(|(x, _)| a.ricos(x).is_none() && ha.enlace(f, c).is_none()) {
                        let (ea, eb) = (a.estilos.estilo(x.estilo), lo.estilos.estilo(y.estilo));
                        let (fa, fb) = (a.estilos.fuente(ea), lo.estilos.fuente(eb));
                        let celda = hoja::Rango::una(f, c).a1();
                        assert_eq!((fa.negrita, fa.cursiva, fa.subrayado, fa.color.unwrap_or(0), fa.tam), (fb.negrita, fb.cursiva, fb.subrayado, fb.color.unwrap_or(0), fb.tam), "{n} hoja {i} {celda}");
                        assert_eq!((ea.relleno, ea.ajustar, ea.giro), (eb.relleno, eb.ajustar, eb.giro), "{n} hoja {i} {celda}");
                        assert_eq!(a.estilos.borde(ea).aba.is_some(), lo.estilos.borde(eb).aba.is_some(), "{n} hoja {i} {celda}");
                    }
                    // Un error escrito sin fórmula solo puede ser una fórmula en ODF (`NA()`).
                    let error_suelto = ha.formula(f, c).is_none() && ha.celda(f, c).is_some_and(|x| x.tipo == Tipo::Error);
                    if !error_suelto {
                        assert_eq!(limpia(ha.formula(f, c)), limpia(hb.formula(f, c)), "{n} hoja {i} celda {}", hoja::Rango::una(f, c).a1());
                    }
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Diferencias de valores visibles, fórmulas y letra entre dos libros (las primeras `max` filas y columnas).
fn diferencias(a: &Libro, b: &Libro, max: u32) -> Vec<String> {
    let mut v = vec![];
    if a.hojas.len() != b.hojas.len() {
        v.push(format!("hojas: {} frente a {}", a.hojas.len(), b.hojas.len()));
    }
    let limpia = |s: Option<String>| s.map(|s| s.replace("_xlfn.", "").replace("_xlws.", "").replace(' ', "").to_uppercase());
    for (ha, hb) in a.hojas.iter().zip(&b.hojas) {
        for (k, x, y) in [("combinadas", ha.combinadas.len(), hb.combinadas.len()), ("comentarios", ha.comentarios.len(), hb.comentarios.len()), ("condicional", ha.condicional.len(), hb.condicional.len())] {
            if x != y {
                v.push(format!("{} {k}: {x} frente a {y}", ha.nombre));
            }
        }
        for f in 0..max.min(ha.usadas.0.max(hb.usadas.0) + 1) {
            for c in 0..max.min(ha.usadas.1.max(hb.usadas.1) + 1) {
                let celda = format!("{}!{}", ha.nombre, hoja::Rango::una(f, c).a1());
                let (va, vb) = (a.visible(ha, f, c), b.visible(hb, f, c));
                if va != vb {
                    v.push(format!("{celda}: «{va}» frente a «{vb}»"));
                }
                let (fa, fb) = (limpia(ha.formula(f, c)), limpia(hb.formula(f, c)));
                if fa != fb && !(fa.is_none() && ha.celda(f, c).is_some_and(|x| x.tipo == Tipo::Error)) {
                    v.push(format!("{celda}: ={} frente a ={}", fa.unwrap_or_default(), fb.unwrap_or_default()));
                }
                if let Some((x, y)) = ha.celda(f, c).zip(hb.celda(f, c)).filter(|(x, _)| a.ricos(x).is_none() && ha.enlace(f, c).is_none()) {
                    let (ea, eb) = (a.estilos.estilo(x.estilo), b.estilos.estilo(y.estilo));
                    let (fa, fb) = (a.estilos.fuente(ea), b.estilos.fuente(eb));
                    if (fa.negrita, fa.cursiva, fa.color.unwrap_or(0), fa.tam, ea.relleno) != (fb.negrita, fb.cursiva, fb.color.unwrap_or(0), fb.tam, eb.relleno) {
                        v.push(format!("{celda}: letra o relleno distintos"));
                    }
                }
            }
        }
    }
    v
}

/// Compara la traducción de ODS reales con lo que saca LibreOffice: `ODF_COMPARAR=a.ods:b.ods cargo test -p odf
/// -- --ignored comparar_con_libreoffice --nocapture`. Para cada ODS: ODS→XLSX aquí frente a LibreOffice, y
/// XLSX de LibreOffice→ODS aquí→XLSX de LibreOffice frente al de partida.
#[test]
#[ignore]
fn comparar_con_libreoffice() {
    let Ok(lista) = std::env::var("ODF_COMPARAR") else { return };
    let dir = std::path::PathBuf::from(format!("{}/.cache/rustyoffice-tests/odf-cmp-{}", std::env::var("HOME").unwrap_or_default(), std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("vuelta")).unwrap();
    let perfil = format!("file://{}", dir.join("perfil").display());
    let soffice = |formato: &str, sal: &std::path::Path, entradas: &[std::path::PathBuf]| {
        let st = std::process::Command::new("timeout")
            .args(["120", "soffice", &format!("-env:UserInstallation={perfil}"), "--headless", "--norestore", "--convert-to", formato, "--outdir"])
            .arg(sal)
            .args(entradas)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        assert!(st.is_ok_and(|s| s.success()), "soffice falló");
    };
    let rutas: Vec<std::path::PathBuf> = lista.split(':').map(Into::into).collect();
    soffice("xlsx", &dir, &rutas);
    let mut total = 0;
    let mut vueltas = vec![];
    for r in &rutas {
        let n = r.file_stem().unwrap().to_string_lossy().to_string();
        let t = std::time::Instant::now();
        let x = a_xlsx(&std::fs::read(r).unwrap()).unwrap();
        let ms = t.elapsed().as_millis();
        let lo_xlsx = std::fs::read(dir.join(format!("{n}.xlsx"))).unwrap();
        let d = diferencias(&libro(&lo_xlsx), &libro(&x.bytes), 200);
        println!("{n}: ODS→XLSX {ms} ms, {} diferencias, avisos {:?}", d.len(), x.avisos);
        for l in d.iter().take(40) {
            println!("  {l}");
        }
        total += d.len();
        let o = de_xlsx(&lo_xlsx).unwrap();
        println!("{n}: XLSX→ODS avisos {:?}", o.avisos);
        std::fs::write(dir.join("vuelta").join(format!("{n}.ods")), o.bytes).unwrap();
        vueltas.push((n, lo_xlsx));
    }
    let entradas: Vec<_> = vueltas.iter().map(|(n, _)| dir.join("vuelta").join(format!("{n}.ods"))).collect();
    std::fs::create_dir_all(dir.join("vuelta2")).unwrap();
    soffice("xlsx", &dir.join("vuelta2"), &entradas);
    for (n, lo_xlsx) in &vueltas {
        let b = std::fs::read(dir.join("vuelta2").join(format!("{n}.xlsx"))).unwrap();
        let d = diferencias(&libro(lo_xlsx), &libro(&b), 200);
        println!("{n}: vuelta por ODS propio, {} diferencias", d.len());
        for l in d.iter().take(40) {
            println!("  {l}");
        }
        total += d.len();
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(total, 0);
}

#[test]
fn imagenes_de_ida_y_vuelta() {
    // PNG de 1×1.
    let png: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8,
        0xCF, 0xC0, 0xF0, 0x1F, 0, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let cuerpo = r#"<table:table table:name="H"><table:shapes><draw:frame draw:name="Logo" svg:width="2cm" svg:height="1cm" svg:x="1cm" svg:y="0.5cm"><draw:image xlink:href="Pictures/logo.png"/></draw:frame></table:shapes><table:table-row><table:table-cell office:value-type="float" office:value="1"/><table:table-cell><draw:frame table:end-cell-address="H.D6" table:end-x="0cm" table:end-y="0cm" svg:width="3cm" svg:height="2cm" svg:x="0cm" svg:y="0cm"><draw:image xlink:href="Pictures/logo.png"/></draw:frame></table:table-cell></table:table-row></table:table>"#;
    let mut q = Paquete::de_bytes(ods("", cuerpo, "", "")).unwrap();
    q.poner("Pictures/logo.png", png.to_vec());
    let o = q.escribir().unwrap();
    let x = a_xlsx(&o).unwrap();
    assert!(x.avisos.is_empty(), "{:?}", x.avisos);
    let l = libro(&x.bytes);
    let imagenes = |l: &Libro| l.hojas[0].objetos.iter().filter(|o| matches!(&o.contenido, hoja::Contenido::Imagen(b) if b.as_slice() == png)).count();
    assert_eq!(imagenes(&l), 2);
    assert!(l.hojas[0].objetos.iter().any(|o| matches!(o.ancla, hoja::Ancla::Dos(a, b) if a.col == 1 && b.col == 3 && b.fila == 5)));
    // Y de vuelta a ODS siguen ahí.
    let o2 = de_xlsx(&x.bytes).unwrap();
    assert!(o2.avisos.is_empty(), "{:?}", o2.avisos);
    let l2 = libro(&a_xlsx(&o2.bytes).unwrap().bytes);
    assert_eq!(imagenes(&l2), 2);
}

/// Contraseñas de hoja y de libro: la clave de ODS vuelve igual y la de Excel se reconoce.
#[test]
fn proteccion_con_contrasena() {
    use ooxml::clave::{odf, ODF_LEGADO, ODF_SHA1, ODF_SHA256};
    let sha = odf("abc");
    // Sheet 1: what LibreOffice writes for a password typed in Calc; sheet 2: an Excel hash under SHA-1.
    let cuerpo = format!(
        "<table:table table:name=\"A\" table:protected=\"true\" table:protection-key=\"{sha}\" table:protection-key-digest-algorithm=\"{ODF_SHA256}\"><loext:table-protection loext:select-protected-cells=\"true\" loext:select-unprotected-cells=\"true\" loext:insert-rows=\"true\"/><table:table-row><table:table-cell office:value-type=\"float\" office:value=\"1\"/></table:table-row></table:table>\
         <table:table table:name=\"B\" table:protected=\"true\" table:protection-key=\"4JNY3MAx69V+qfkjRipnoRWyILo=\" table:protection-key-digest-algorithm=\"{ODF_LEGADO}\" loext:protection-key-digest-algorithm-2=\"{ODF_SHA1}\"><table:table-row><table:table-cell/></table:table-row></table:table>"
    );
    let b = ods("", &cuerpo, "", "");
    // The ODS helper builds office:spreadsheet bare: lock the structure by hand.
    let mut q = Paquete::de_bytes(b).unwrap();
    let c = String::from_utf8(q.parte("content.xml").unwrap().to_vec()).unwrap();
    let c = c.replace("<office:spreadsheet>", &format!("<office:spreadsheet table:structure-protected=\"true\" table:protection-key=\"{sha}\" table:protection-key-digest-algorithm=\"{ODF_SHA256}\">"));
    let c = c.replace(" office:version=\"1.3\">", " xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\" office:version=\"1.3\">");
    q.poner("content.xml", c.into_bytes());
    let x = a_xlsx(&q.escribir().unwrap()).unwrap();
    let l = libro(&x.bytes);
    let (a, b) = (&l.hojas[0], &l.hojas[1]);
    assert!(a.protegida && b.protegida && l.estructura);
    assert_eq!((a.claves.abre("abc"), a.claves.abre("abd")), (Some(true), Some(false)));
    // The Excel hash is recovered, so Excel can check it too.
    assert_eq!((b.claves.legado, b.claves.abre("abc")), (Some(0xCC1A), Some(true)));
    assert_eq!(l.claves_libro.abre("abc"), Some(true));
    use hoja::proteccion::Permiso;
    assert!(a.permisos.permite(Permiso::InsertarFilas) && !a.permisos.permite(Permiso::BorrarFilas) && a.permisos.permite(Permiso::SeleccionBloqueadas));
    // And back: the same keys and permissions.
    let o = de_xlsx(&x.bytes).unwrap();
    assert!(o.avisos.is_empty(), "{:?}", o.avisos);
    let c = String::from_utf8(Paquete::de_bytes(o.bytes).unwrap().parte("content.xml").unwrap().to_vec()).unwrap();
    assert!(c.contains(&format!("table:protection-key=\"{sha}\" table:protection-key-digest-algorithm=\"{ODF_SHA256}\"")), "{c}");
    assert!(c.contains("table:protection-key=\"4JNY3MAx69V+qfkjRipnoRWyILo=\""));
    assert!(c.contains("<office:spreadsheet table:structure-protected=\"true\" table:protection-key="));
    assert!(c.contains("loext:insert-rows=\"true\"") && !c.contains("loext:delete-rows"));
    assert!(!c.contains("abc"));
}

/// Una hoja de Excel con la contraseña nueva (SHA-512) no puede llevarla a ODS: se avisa.
#[test]
fn proteccion_de_excel_a_ods() {
    let mut q = hoja::nuevo::plantilla("H");
    let s = String::from_utf8(q.parte("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
    q.poner("xl/worksheets/sheet1.xml", s.replace("<sheetData/>", "<sheetData/><sheetProtection password=\"CC1A\" sheet=\"1\" formatCells=\"0\"/>").into_bytes());
    let o = de_xlsx(&q.escribir().unwrap()).unwrap();
    assert!(o.avisos.is_empty(), "{:?}", o.avisos);
    let c = String::from_utf8(Paquete::de_bytes(o.bytes).unwrap().parte("content.xml").unwrap().to_vec()).unwrap();
    assert!(c.contains("table:protection-key=\"4JNY3MAx69V+qfkjRipnoRWyILo=\""), "{c}");
    let s2 = s.replace("<sheetData/>", "<sheetData/><sheetProtection algorithmName=\"SHA-512\" hashValue=\"AA==\" saltValue=\"AA==\" spinCount=\"1\" sheet=\"1\"/>");
    q.poner("xl/worksheets/sheet1.xml", s2.into_bytes());
    let o = de_xlsx(&q.escribir().unwrap()).unwrap();
    assert_eq!(o.avisos.len(), 1);
}

#[test]
fn filtros_con_condiciones() {
    use hoja::filtro::{Comparar, Condicion, Criterio};
    let mut q = hoja::nuevo::plantilla("H");
    let mut l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
    let mut e = hoja::edicion::Editor::de_paquete(q).unwrap();
    let datos = [["Nombre", "Importe", "Otro", "Color"], ["Ana", "50", "1", "rojo"], ["Berta", "10", "2", ""], ["Carlos", "30", "3", "azul"], ["Andrés", "40", "4", "rojo"]];
    let v: Vec<(u32, u32, String)> = datos.iter().enumerate().flat_map(|(f, x)| x.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect();
    e.escribir(&mut l, 0, v).unwrap();
    let c = |op, v: &str| Condicion { op, valor: v.into() };
    let r = hoja::Rango { f0: 0, c0: 0, f1: 4, c1: 3 };
    e.filtrar_por(&mut l, 0, 0, Some(Criterio::Condiciones { y: false, lista: vec![c(Comparar::Igual, "a*"), c(Comparar::Igual, "*os")] }), Some(r)).unwrap();
    e.filtrar_por(&mut l, 0, 1, Some(Criterio::Condiciones { y: true, lista: vec![c(Comparar::MayorIgual, "20"), c(Comparar::Menor, "50")] }), None).unwrap();
    e.filtrar_por(&mut l, 0, 2, Some(Criterio::Mejores { arriba: false, porcentaje: true, n: 75. }), None).unwrap();
    e.filtrar_columna(&mut l, 0, 3, Some(vec!["rojo".into(), "azul".into(), "".into()])).unwrap();
    let antes = l.hojas[0].filtro.clone();
    let vistas = |l: &Libro| (1..5).filter(|f| l.hojas[0].alto.tam(*f) > 0.).collect::<Vec<u32>>();
    assert_eq!(vistas(&l), [3]);
    let x = e.bytes(&l).unwrap();
    let o = de_xlsx(&x).unwrap();
    assert!(o.avisos.is_empty(), "{:?}", o.avisos);
    let contenido = String::from_utf8(Paquete::de_bytes(o.bytes.clone()).unwrap().parte("content.xml").unwrap().to_vec()).unwrap();
    assert!(contenido.contains("<table:filter><table:filter-or><table:filter-and>"), "{contenido}");
    assert!(contenido.contains("table:operator=\"bottom percent\""), "{contenido}");
    // ODF's names for text conditions, the ones LibreOffice understands.
    assert!(contenido.contains("table:value=\"a\" table:operator=\"begins-with\"") && contenido.contains("table:operator=\"ends-with\""), "{contenido}");
    let m = libro(&a_xlsx(&o.bytes).unwrap().bytes);
    assert_eq!(m.hojas[0].filtro, antes);
    assert_eq!(vistas(&m), [3]);
}

#[test]
fn saltos_de_pagina() {
    let mut q = hoja::nuevo::plantilla("H");
    let mut l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
    let mut e = hoja::edicion::Editor::de_paquete(q).unwrap();
    e.escribir(&mut l, 0, (0..30).map(|f| (f, 0, f.to_string())).collect()).unwrap();
    e.ancho(&mut l, 0, 2, 2, 120.).unwrap();
    // A row with data, an empty one past the data, and two columns.
    for (filas, n) in [(true, 10), (true, 40), (false, 2), (false, 5)] {
        e.salto_pagina(&mut l, 0, filas, n, true).unwrap();
    }
    e.titulos_impresion(&mut l, 0, Some((0, 0)), Some((0, 1))).unwrap();
    let o = de_xlsx(&e.bytes(&l).unwrap()).unwrap();
    assert!(o.avisos.is_empty(), "{:?}", o.avisos);
    let c = String::from_utf8(Paquete::de_bytes(o.bytes.clone()).unwrap().parte("content.xml").unwrap().to_vec()).unwrap();
    assert!(c.contains("fo:break-before=\"page\""), "{c}");
    let m = libro(&a_xlsx(&o.bytes).unwrap().bytes);
    assert_eq!(m.hojas[0].impresion.saltos, (vec![10, 40], vec![2, 5]));
    assert_eq!((m.zona_impresa(0).1, m.columnas_impresas(0)), (Some((0, 0)), Some((0, 1))));
    assert!((m.hojas[0].ancho.tam(2) - 120.).abs() < 2.);
    assert_eq!(ver(&m, 0, "A30"), "29");
}

#[test]
fn imagen_insertada_pasa_por_ods() {
    let mut q = hoja::nuevo::plantilla("H");
    let mut l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
    let mut e = hoja::edicion::Editor::de_paquete(q).unwrap();
    let png = b"\x89PNG\r\n\x1a\nfalso".to_vec();
    e.insertar_imagen(&mut l, 0, (3, 2), png.clone(), "png", (100, 50)).unwrap();
    let o = de_xlsx(&e.bytes(&l).unwrap()).unwrap();
    assert!(o.avisos.is_empty(), "{:?}", o.avisos);
    let x = a_xlsx(&o.bytes).unwrap().bytes;
    let m = libro(&x);
    let ob = &m.hojas[0].objetos;
    assert_eq!(ob.len(), 1);
    assert!(matches!(&ob[0].contenido, hoja::Contenido::Imagen(b) if **b == png));
    // ODS places pictures by position on the sheet: the same place, maybe said otherwise.
    let h = &m.hojas[0];
    let c = hoja::objetos::caja(h, &ob[0].ancla);
    // Still on cell C4 (the default row height is not exactly the same in ODS).
    let dentro = |x: f64, e: &hoja::Eje, k: u32| x >= e.pos(k) - 1. && x < e.pos(k + 1);
    assert!(dentro(c[0], &h.ancho, 2) && dentro(c[1], &h.alto, 3) && (c[2] - 100.).abs() < 2., "{c:?}");
}
